//! The flounce on the pattern (M8, `docs/plans/M8-volant.md`, T4): its rings against the line they
//! are sewn to at the nine sizes, what the garment gives up for it, and what refuses it.

#[path = "common/fly.rs"]
#[allow(dead_code)]
mod common;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use common::{SIZES, edit, far, points, settle, view};
use mou_core::{
    CentreKind, Closure, ClosureFrom, ClosureKind, Command, CurveId, EdgeKey, Edit, Engine,
    ExtraKind, FabricView, FlounceProblem, FlounceSpec, GestureId, Lang, Paper, PieceId,
    SewingStepKind, SewingStepView, Slit,
};
use mou_pattern::flounce::FlounceMark;

/// A line of a golden garment, and what the flounce on it is: cut twice, closed.
struct Case {
    name: &'static str,
    curve: CurveId,
    pair: bool,
    closed: bool,
}

const fn case(name: &'static str, curve: u32, pair: bool, closed: bool) -> Case {
    let curve = CurveId(curve);
    Case {
        name,
        curve,
        pair,
        closed,
    }
}

/// A hem, a hem that is a circle, a neckline that opens at the back, a gathered sleeve end, the
/// end of a trouser leg.
const CASES: [Case; 5] = [
    case("gonna-guidata", 1, false, true),
    case("gonna-ruota", 1, false, true),
    case("abito", 0, false, false),
    case("corpetto-manica", 11, true, true),
    case("pantaloni", 1, true, true),
];

/// The sentences checked here are Italian; those in English are in `flounce_pdf.rs`.
fn load(name: &str, size: u32) -> Engine {
    let mut engine = common::load(name, size);
    engine.submit(Command::SetLanguage { lang: Lang::It });
    settle(&mut engine);
    engine
}

fn flounce(engine: &mut Engine, curve: CurveId, spec: Option<(f64, f64)>) {
    let flounce = spec.map(|(depth_mm, fullness)| FlounceSpec { depth_mm, fullness });
    let gesture = GestureId(700);
    engine.submit(Command::SetFlounce {
        curve,
        flounce,
        gesture,
    });
    engine.submit(Command::EndGesture { gesture });
    settle(engine);
}

fn why(engine: &Engine) -> Option<FlounceProblem> {
    engine.scene().pattern.flounces().why_not()
}

/// The table and the print, as they leave the core; the revision only counts.
fn shown(engine: &mut Engine) -> (String, Vec<f32>, Vec<Vec<u8>>) {
    let mut own = view(engine).clone();
    own.revision = 0;
    let own = serde_json::to_string(&own).expect("writes");
    let geometry = engine.pattern_geometry().to_vec();
    let prints = [Paper::A4, Paper::A0].map(|paper| print(engine, paper, &[]));
    (own, geometry, prints.to_vec())
}

fn print(engine: &mut Engine, paper: Paper, sizes: &[u32]) -> Vec<u8> {
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let pdf = engine.take_export();
    let why = engine.write_update_json().unwrap_or_default();
    assert!(pdf.starts_with(b"%PDF-"), "no PDF at {sizes:?}: {why}");
    pdf
}

/// The inner edge of the rings is as long as the garment, edge by edge, and every notch meets the
/// garment where it is as far along.
#[test]
fn the_rings_are_as_long_as_their_line_at_every_size() {
    for of in CASES {
        for size in SIZES {
            let mut engine = load(of.name, size);
            flounce(&mut engine, of.curve, Some((80.0, 2.0)));
            let (name, pattern) = (of.name, &engine.scene().pattern);
            assert_eq!(why(&engine), None, "{name} {size}");
            let set = pattern.flounces();
            let own = set.held().unwrap_or_else(|| panic!("{name} {size}"));
            assert_eq!((own.pair, own.piece.closed), (of.pair, of.closed), "{name}");
            let mut sewn = vec![0.0; own.host.len()];
            for (cut, part) in set.cuts().iter().zip(own.piece.parts()) {
                assert_eq!(cut.pair, of.pair);
                for (edge, k) in cut.piece.edges.iter().zip(part.stretches.clone()) {
                    sewn[k as usize] += edge.len_mm;
                }
            }
            let shown = view(&engine);
            let mut line = 0.0;
            for (host, sewn) in own.host.iter().zip(&sewn) {
                let id = pattern.seam_pieces().nth(host.piece as usize);
                let piece = shown.pieces.iter().find(|p| Some(p.id) == id);
                let edge = &piece.expect("a piece").edges[host.edge as usize];
                // What the table draws, over what a gathered border is gathered by.
                let drawn = points(&engine, edge.span);
                let drawn: f64 = drawn.windows(2).map(|w| w[0].distance(w[1])).sum();
                let ratio = host.printed_mm / host.sewn_mm;
                assert!(
                    (drawn / ratio - sewn).abs() < 0.1,
                    "{name} {size}: {drawn} {sewn}"
                );
                line += drawn / ratio;
            }
            let inner: f64 = sewn.iter().sum();
            assert!((inner - line).abs() < 1.0, "{name} {size}: {inner} {line}");
            assert_eq!(shown.flounces[0].rings as usize, set.cuts().len());
            assert!((shown.flounces[0].len_mm - inner).abs() < 0.01);
        }
    }
}

/// The two ends of every notch at a seam are corners of the garment that meet there; the marks
/// between the seams are on the garment too.
#[test]
fn the_notches_meet_the_garment() {
    for of in CASES {
        let mut engine = load(of.name, 44);
        flounce(&mut engine, of.curve, Some((80.0, 2.0)));
        let pattern = &engine.scene().pattern;
        let own = pattern.flounces().held().expect("a flounce");
        let mut between = 0;
        for part in 0..own.piece.parts().len() {
            for notch in own.piece.notches(part) {
                let at = notch.origins.map(|o| {
                    let host = own.host[o.stretch as usize];
                    (host, host.printed_at(o.along_mm))
                });
                if notch.mark == FlounceMark::Seam {
                    for (host, mm) in at {
                        let off = mm.min(host.printed_mm - mm).abs();
                        assert!(off < 1e-6, "{}: {mm}", of.name);
                    }
                } else if notch.mark != FlounceMark::End {
                    between += 1;
                    let (host, mm) = at[0];
                    let found = pattern.flounces().joints().iter().any(|j| {
                        (j.piece, j.edge) == (host.piece, host.edge) && (j.s_mm - mm).abs() < 0.01
                    });
                    assert!(found, "{}: {mm}", of.name);
                }
            }
        }
        assert!(between > 0, "{}", of.name);
    }
}

/// The flounce runs from left to right with itself above the line, as a waistband: on the same waist
/// the two have the same seams in the same order.
#[test]
fn it_runs_as_a_waistband_does() {
    let mut engine = load("gonna-guidata", 44);
    let waist = CurveId(0);
    flounce(&mut engine, waist, Some((60.0, 2.0)));
    let own = engine
        .scene()
        .pattern
        .flounces()
        .held()
        .expect("one")
        .clone();
    flounce(&mut engine, waist, None);
    common::band(&mut engine);
    let band = engine.scene().pattern.bands().bands()[0].clone();
    assert!((band.piece.ring_mm - own.len_mm()).abs() < 1e-6);
    let mut from = 0.0;
    let mut seen = 0;
    for (k, host) in own.host.iter().enumerate() {
        // Where a stretch starts there is a notch of the band, with the same two edges.
        let notches = band.piece.parts.iter().zip(0..).flat_map(|(part, i)| {
            let own = band.piece.notches_of(i).iter();
            own.map(move |n| (part.from_mm + n.at_mm, n.origins))
        });
        let before = own.host[(k + own.host.len() - 1) % own.host.len()];
        for (at, origins) in notches.filter(|(at, _)| (at - from).abs() < 1e-6) {
            let edges = origins.map(|o| (o.piece, o.edge, o.place));
            let want = [before, *host].map(|h| (h.piece, h.edge, h.place));
            assert_eq!(edges, want, "at {at}");
            seen += 1;
        }
        from += host.sewn_mm;
    }
    assert!(seen >= 2, "{seen}");
}

/// The hem is cut with the margin of the flounce and is not turned up; the document keeps what the
/// user chose, and it comes back.
#[test]
fn the_hem_gives_way() {
    let mut engine = load("gonna-guidata", 44);
    let hem = CurveId(1);
    let piece = view(&engine).pieces[0].id;
    let edge = EdgeKey { piece, curve: hem };
    let depth = |engine: &Engine| {
        let own = view(engine).pieces.iter().find(|p| p.id == piece);
        let own = own.expect("the piece");
        let edge = own.edges.iter().find(|e| e.curve == hem).expect("the hem");
        let line = points(engine, edge.span);
        let mut cut = points(engine, own.cut_line);
        cut.push(cut[0]);
        let real = far(line[line.len() / 2], &cut);
        assert!((real - edge.allowance_mm).abs() < 0.1, "{real}");
        real
    };
    let steps = |engine: &Engine| -> Vec<_> {
        view(engine)
            .sewing
            .iter()
            .map(|s| s.kind)
            .collect::<Vec<_>>()
    };
    let mm = Some(30.0);
    edit(&mut engine, Edit::SetEdgeAllowance { edge, mm });
    assert!((depth(&engine) - 30.0).abs() < 0.1);
    let before = steps(&engine);
    flounce(&mut engine, hem, Some((80.0, 2.0)));
    assert!((depth(&engine) - 10.0).abs() < 0.1);
    let as_flounce = |k: &SewingStepKind| match k {
        SewingStepKind::Hem => SewingStepKind::Flounce,
        k => *k,
    };
    let want: Vec<_> = before.iter().map(as_flounce).collect();
    assert_eq!(steps(&engine), want);
    let label = view(&engine).flounces[0].label;
    assert_eq!(view(&engine).sewing.last().map(|s| s.label), Some(label));
    assert!(view(&engine).seams.iter().all(|s| s.label < label));
    assert_eq!(engine.document().edges.allowance_setting(edge), Some(30.0));
    flounce(&mut engine, hem, None);
    assert!((depth(&engine) - 30.0).abs() < 0.1);
}

/// It starts and ends where the border opens.
#[test]
fn a_slit_opens_it() {
    let mut engine = load("abito", 44);
    let hem = CurveId(11);
    flounce(&mut engine, hem, Some((80.0, 2.0)));
    let whole = engine
        .scene()
        .pattern
        .flounces()
        .held()
        .expect("one")
        .clone();
    assert!(whole.piece.closed);
    let (curve, from) = (CurveId::CENTRE_BACK, ClosureFrom::End);
    let slit = |mm| Some(Slit { from, mm });
    let edit_slit = |engine: &mut Engine, curve, slit| edit(engine, Edit::SetSlit { curve, slit });
    edit_slit(&mut engine, curve, slit(200.0));
    let own = engine
        .scene()
        .pattern
        .flounces()
        .held()
        .expect("one")
        .clone();
    assert!(!own.piece.closed);
    assert!((own.len_mm() - whole.len_mm()).abs() < 1e-6);
    let ends = [own.host[0], own.host[own.host.len() - 1]];
    assert_eq!(ends[0].piece, ends[1].piece);
    assert_ne!(ends[0].place.across(), ends[1].place.across());
}

/// The one-shoulder dress has its waist all round. With a zip down the side and past it, the flounce in
/// that waist starts and ends at the zip, its ends hemmed; one that stops at the waist leaves it whole.
#[test]
fn a_zip_across_the_waist_opens_the_ring() {
    for size in SIZES {
        let mut engine = load("abito-monospalla", size);
        let zip = |mm| {
            Some(Closure {
                from: ClosureFrom::Start,
                mm,
                kind: ClosureKind::Zip,
            })
        };
        let (curve, closure) = (CurveId(2), zip(None));
        edit(&mut engine, Edit::SetClosure { curve, closure });
        flounce(&mut engine, CurveId(4), Some((50.0, 1.5)));
        let own = engine.scene().pattern.flounces().held().expect("one");
        assert!(own.piece.closed && !own.opens, "{size}: down to the waist");
        let whole = own.len_mm();

        let (curve, closure) = (CurveId(14), zip(Some(200.0)));
        edit(&mut engine, Edit::SetClosure { curve, closure });
        let closures = &view(&engine).closures;
        assert!(closures.iter().all(|c| c.problem.is_none()), "{closures:?}");
        let own = engine.scene().pattern.flounces().held().expect("one");
        assert!(!own.piece.closed && own.opens, "{size}");
        assert_eq!(own.piece.tapered, [false; 2], "{size}");
        assert!((own.len_mm() - whole).abs() < 1e-6, "{size}");
        // From one side of the zip to the other: the edges beside its two ends are open.
        let set = engine.scene().pattern.closures();
        let ends = [(own.host[0], true), (own.host[own.host.len() - 1], false)];
        for (host, first) in ends {
            let mut ids = engine.scene().pattern.seam_pieces();
            let id = ids.nth(host.piece as usize);
            let piece = view(&engine).pieces.iter().find(|p| Some(p.id) == id);
            let count = u32::try_from(piece.expect("a piece").edges.len()).expect("small");
            // Against the outline: it comes to the edge at its end.
            let next = host.edge + if first == host.reversed { 1 } else { count - 1 };
            let open = |e: &&mou_core::scene::ClosureEdge| e.open_mm.is_some();
            let mut open = set.edges.iter().filter(open);
            let beside = (host.piece, next % count);
            assert!(open.any(|e| (e.piece, e.edge) == beside), "{size}");
        }
        assert_ne!(ends[0].0.piece, ends[1].0.piece, "{size}");
    }
}

/// The chip of the line selected says before the tap what the pattern says after it, on every line of
/// every garment; without one it is no line for a flounce.
#[test]
fn the_chip_says_before_the_tap_what_the_pattern_says_after() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let names = std::fs::read_dir(dir).expect("the golden garments");
    let names = names.filter_map(|e| e.ok()?.file_name().into_string().ok());
    let mut names: Vec<String> = names.filter(|n| !n.contains('.')).collect();
    names.sort();
    let (mut takes, mut whys) = (0, Vec::new());
    for name in &names {
        let mut engine = load(name, 44);
        let own = engine.document().edges.flounces().one();
        if let Some(own) = own {
            flounce(&mut engine, own.on, None);
        }
        // Something in the way of some.
        if name == "abito" {
            let (from, mm, kind) = (ClosureFrom::Start, Some(200.0), ClosureKind::Zip);
            let (curve, closure) = (CurveId(14), Some(Closure { from, mm, kind }));
            edit(&mut engine, Edit::SetClosure { curve, closure });
            let (curve, mm) = (CurveId(0), Some(50.0));
            edit(&mut engine, Edit::SetFacing { curve, mm });
        }
        // The chip looks at the garment as it is, and the edit puts the flounce in the place of a
        // collar or a cuff: without them the two speak of the same garment.
        if name == "camicia" {
            let (curve, on, gesture) = (CurveId(0), false, GestureId(88));
            engine.submit(Command::SetCollar { curve, on, gesture });
            engine.submit(Command::EndGesture { gesture });
            settle(&mut engine);
            let (curve, mm) = (CurveId(11), None);
            engine.submit(Command::SetCuff { curve, mm, gesture });
            engine.submit(Command::EndGesture { gesture });
            settle(&mut engine);
        }
        let lines = engine.document().lines.curves().map(|c| c.id);
        for curve in lines.collect::<Vec<_>>() {
            engine.submit(Command::SelectCurve { id: curve });
            settle(&mut engine);
            let what = format!("{name}, {curve:?}");
            let chip = engine.interaction().flounce;
            let chosen = engine.interaction().selection.is_some();
            flounce(&mut engine, curve, Some((80.0, 2.0)));
            let own = &view(&engine).flounces;
            if chosen {
                assert_eq!(
                    chip.map(|c| c.curve),
                    own.first().map(|r| r.curve),
                    "{what}"
                );
                let after = own.first().and_then(|r| r.problem);
                assert_eq!(chip.and_then(|c| c.problem), after, "{what}");
                if own.first().is_some_and(|r| r.problem.is_none()) {
                    takes += 1;
                    assert_eq!(engine.interaction().flounce, None, "{what}: it is there");
                }
                whys.extend(after.filter(|why| !whys.contains(why)));
            }
            flounce(&mut engine, curve, None);
        }
    }
    assert!(takes > 30, "{takes}");
    for why in [
        FlounceProblem::Centre,
        FlounceProblem::Opening,
        FlounceProblem::Sewn,
        FlounceProblem::Band,
        FlounceProblem::Facing,
        FlounceProblem::Buttons,
        FlounceProblem::NotClosed,
    ] {
        assert!(whys.contains(&why), "{why:?} of {whys:?}");
    }
}

/// On a centre that is cut on the fold afterwards nothing shows it: it gives way to one asked on
/// another line, and an undo brings it back.
#[test]
fn one_that_nothing_shows_gives_way() {
    let mut engine = load("abito-lungo", 44);
    let front = CurveId::CENTRE_FRONT;
    flounce(&mut engine, front, Some((80.0, 2.0)));
    assert!(engine.scene().pattern.flounces().held().is_some());
    let mut fold = |kind| {
        let pieces: Vec<PieceId> = view(&engine).pieces.iter().map(|p| p.id).collect();
        for piece in pieces {
            let own = view(&engine).pieces.iter().find(|p| p.id == piece);
            let mut edges = own.expect("it").edges.iter();
            if edges.any(|e| e.centre == Some(front)) {
                let edge = EdgeKey {
                    piece,
                    curve: front,
                };
                edit(&mut engine, Edit::SetEdgeCentre { edge, kind });
            }
        }
    };
    fold(Some(CentreKind::Fold));
    assert_eq!(view(&engine).flounces.len(), 0, "nothing shows it");
    let own = |engine: &Engine| engine.document().edges.flounces().one().map(|r| r.on);
    assert_eq!(own(&engine), Some(front));
    let hem = CurveId(11);
    flounce(&mut engine, hem, Some((80.0, 2.0)));
    assert_eq!(own(&engine), Some(hem));
    assert_eq!(why(&engine), None);
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(own(&engine), Some(front));
    // One that shows does not.
    engine.submit(Command::Undo {});
    settle(&mut engine);
    while view(&engine).flounces.is_empty() {
        engine.submit(Command::Undo {});
        settle(&mut engine);
    }
    flounce(&mut engine, hem, Some((80.0, 2.0)));
    assert_eq!(own(&engine), Some(front));
}

/// What refuses a flounce leaves the garment as it is without, and says why.
#[test]
fn the_exclusions_say_why() {
    let spec = Some((80.0, 2.0));
    let refused = |engine: &mut Engine, curve, problem, what: &str| {
        let before = shown(engine);
        flounce(engine, curve, spec);
        assert_eq!(why(engine), Some(problem), "{what}");
        let own = view(engine);
        assert_eq!(own.flounces[0].problem, Some(problem));
        assert!(own.extras.iter().all(|e| e.kind != ExtraKind::Flounce));
        assert_eq!(own.flounce_edges.len(), 0);
        let after = shown(engine);
        assert_eq!(after.1, before.1, "{what}: the table");
        // The cover says that it is missing; the sheets are those without it.
        for (after, before) in after.2.iter().zip(&before.2) {
            let sheets = |pdf: &[u8]| {
                let mut pages = pdf_read::read(pdf).pages;
                pages.retain(|p| p.texts.iter().any(|t| t.contains(" \u{B7} foglio ")));
                pages.into_iter().map(|p| p.written).collect::<Vec<_>>()
            };
            assert_ne!(sheets(after).len(), 0);
            assert_eq!(sheets(after), sheets(before), "{what}: the sheets");
            let said = pdf_read::read(after).pages;
            let mut said = said.iter().flat_map(|p| &p.texts);
            let missing = "manca il volant che hai chiesto";
            assert!(said.any(|t| t.contains(missing)), "{what}: the cover");
        }
        flounce(engine, curve, None);
        assert!(shown(engine) == before, "{what}: taken away");
    };
    let waist = CurveId(0);
    let mut engine = load("gonna-guidata", 44);
    common::band(&mut engine);
    refused(&mut engine, waist, FlounceProblem::Band, "a waistband");

    // Half of one, drawn without the symmetry.
    let mut engine = load("gonna", 44);
    refused(&mut engine, CurveId(1), FlounceProblem::NotClosed, "half");
    refused(
        &mut engine,
        CurveId(4),
        FlounceProblem::NotClosed,
        "its seam",
    );

    let mut engine = load("abito", 44);
    let (curve, mm) = (CurveId(0), Some(50.0));
    edit(&mut engine, Edit::SetFacing { curve, mm });
    refused(&mut engine, curve, FlounceProblem::Facing, "a facing");
    // The seam at the waist of the dress, the centre back that opens to put it on, a dart.
    refused(
        &mut engine,
        CurveId(4),
        FlounceProblem::Centre,
        "a waist seam",
    );
    let back = CurveId::CENTRE_BACK;
    refused(&mut engine, back, FlounceProblem::Opening, "the opening");
    refused(&mut engine, CurveId(7), FlounceProblem::Sewn, "a dart");
    // The seam of the side with a zip.
    let (from, mm, kind) = (ClosureFrom::Start, Some(200.0), ClosureKind::Zip);
    let closure = Some(Closure { from, mm, kind });
    let curve = CurveId(14);
    edit(&mut engine, Edit::SetClosure { curve, closure });
    refused(&mut engine, curve, FlounceProblem::Opening, "a zip");

    let mut engine = load("gonna-guidata", 44);
    let (curve, gesture) = (CurveId(2), GestureId(7));
    let on = true;
    engine.submit(Command::SetPocket { curve, on, gesture });
    engine.submit(Command::EndGesture { gesture });
    settle(&mut engine);
    refused(&mut engine, curve, FlounceProblem::Opening, "a pocket");

    let mut engine = load("abito-chemisier", 44);
    refused(&mut engine, CurveId(11), FlounceProblem::Buttons, "buttons");

    // Open at the centre back and at the front.
    let mut engine = load("corpetto-manica", 44);
    let fronts: Vec<PieceId> = view(&engine).pieces.iter().map(|p| p.id).collect();
    for piece in fronts {
        let own = view(&engine).pieces.iter().find(|p| p.id == piece);
        let mut edges = own.expect("it").edges.iter();
        if edges.any(|e| e.centre == Some(CurveId::CENTRE_FRONT)) {
            let curve = CurveId::CENTRE_FRONT;
            let (edge, kind) = (EdgeKey { piece, curve }, Some(CentreKind::Open));
            edit(&mut engine, Edit::SetEdgeCentre { edge, kind });
        }
    }
    let neck = CurveId(0);
    refused(&mut engine, neck, FlounceProblem::Openings, "two openings");
}

/// With the zip of the user the flounce of the neckline opens there.
#[test]
fn a_zip_opens_the_neckline() {
    let mut engine = load("abito", 44);
    let curve = CurveId::CENTRE_BACK;
    let (from, mm) = (ClosureFrom::Start, Some(400.0));
    let kind = ClosureKind::Zip;
    let closure = Some(Closure { from, mm, kind });
    edit(&mut engine, Edit::SetClosure { curve, closure });
    flounce(&mut engine, CurveId(0), Some((60.0, 2.0)));
    let own = engine.scene().pattern.flounces().held().expect("one");
    assert!(!own.piece.closed);
}

/// More fabric to buy, and the rings among the pieces of the sheets.
#[test]
fn the_fabric_and_the_sheets_have_the_rings() {
    let mut engine = load("gonna-ruota", 44);
    engine.submit(Command::PreviewPrint {
        paper: Some(Paper::A0),
        sizes: Box::default(),
    });
    settle(&mut engine);
    let need = |engine: &Engine| match view(engine).fabric {
        Some(FabricView::Need { length_mm, .. }) => length_mm,
        _ => panic!("no fabric"),
    };
    let before = need(&engine);
    flounce(&mut engine, CurveId(1), Some((150.0, 2.0)));
    let rings = engine.scene().pattern.flounces().cuts().len();
    assert!(rings > 1);
    assert!(need(&engine) > before + 200.0, "{} {before}", need(&engine));
    let own = view(&engine);
    let extras = own.extras.iter().filter(|e| e.kind == ExtraKind::Flounce);
    assert_eq!(extras.count(), rings);
    let pages = own.pages.as_ref().expect("the sheets");
    assert_eq!(pages.extras.len(), rings);
    assert_eq!(pages.blocked, None);
    // They do not lie one on the other on the table.
    let boxes: Vec<_> = own
        .extras
        .iter()
        .map(|e| {
            let line = points(&engine, e.cut_line);
            let at = glam::DVec2::new(e.at_mm[0].into(), e.at_mm[1].into());
            let low = line
                .iter()
                .copied()
                .reduce(glam::DVec2::min)
                .expect("a line");
            let high = line
                .iter()
                .copied()
                .reduce(glam::DVec2::max)
                .expect("a line");
            (low + at, high + at)
        })
        .collect();
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[..i] {
            assert!(a.0.cmpge(b.1).any() || b.0.cmpge(a.1).any(), "{a:?} {b:?}");
        }
    }
}

/// The sizes cut in as many rings share a drawing, the others have another with their sizes in the
/// name; each size has the fabric of its own.
#[test]
fn the_sizes_nest_by_groups() {
    let mut engine = load("gonna-ruota", 44);
    flounce(&mut engine, CurveId(1), Some((80.0, 2.0)));
    let mut counts = Vec::new();
    for size in SIZES {
        let mut one = load("gonna-ruota", size);
        flounce(&mut one, CurveId(1), Some((80.0, 2.0)));
        counts.push(one.scene().pattern.flounces().cuts().len());
    }
    let groups: std::collections::BTreeSet<_> = counts.iter().copied().collect();
    assert!(groups.len() > 1, "{counts:?}");
    engine.submit(Command::CheckSizes {});
    settle(&mut engine);
    for paper in [Paper::A4, Paper::A0] {
        let pdf = print(&mut engine, paper, &SIZES);
        let pages = pdf_read::read(&pdf).pages;
        let said: Vec<String> = pages.iter().flat_map(|p| p.texts.clone()).collect();
        let said = said.join(" ");
        for &rings in &groups {
            for k in 1..=rings {
                let name = format!("Volant {k} di {rings}, tagli");
                assert!(said.contains(&name), "{name}: {counts:?}");
            }
        }
        // Sizes cut alike: no groups to tell.
        let alike = [SIZES[7], SIZES[8]];
        assert_eq!(counts[7], counts[8], "{counts:?}");
        let pdf = print(&mut engine, paper, &alike);
        let pages = pdf_read::read(&pdf).pages;
        let said: Vec<String> = pages.iter().flat_map(|p| p.texts.clone()).collect();
        let said = said.join(" ");
        assert!(said.contains(&format!("Volant 1 di {}", counts[7])));
        assert!(!said.contains(&format!("Volant 1 di {}, tagli", counts[7])));
    }
}

/// Rings that come out of the waist, one size and nested: they print, and the sheets hold them.
#[test]
fn a_tapered_flounce_prints() {
    let mut engine = load("abito", 44);
    flounce(&mut engine, CurveId(14), Some((80.0, 2.0)));
    let cut = &engine.scene().pattern.flounces().cuts()[0];
    assert_eq!(cut.piece.edges.len(), 4);
    engine.submit(Command::CheckSizes {});
    settle(&mut engine);
    for paper in [Paper::A4, Paper::A0] {
        for sizes in [&[][..], &SIZES[..]] {
            let pages = pdf_read::read(&print(&mut engine, paper, sizes)).pages;
            let said: Vec<String> = pages.iter().flat_map(|p| p.texts.clone()).collect();
            assert!(said.join(" ").contains("Volant 1 di 2"), "{sizes:?}");
        }
    }
}

/// With a waistband, a pocket and a facing beside it, every piece is still itself in the print.
#[test]
fn it_goes_with_the_other_pieces() {
    let mut engine = load("pantaloni", 44);
    common::band(&mut engine);
    common::close(&mut engine, ClosureKind::Fly, 160.0);
    let (curve, on, gesture) = (CurveId(3), true, GestureId(4));
    engine.submit(Command::SetPocket { curve, on, gesture });
    settle(&mut engine);
    let before = view(&engine).clone();
    flounce(&mut engine, CurveId(1), Some((80.0, 2.0)));
    let own = view(&engine);
    let rings = own.flounces[0].rings as usize;
    assert_eq!(own.extras.len(), before.extras.len() + rings);
    for (a, b) in before.extras.iter().zip(&own.extras[rings..]) {
        assert_eq!((a.kind, &a.name, a.label), (b.kind, &b.name, b.label));
        assert_eq!((a.len_mm, a.outline.count), (b.len_mm, b.outline.count));
    }
    engine.submit(Command::CheckSizes {});
    settle(&mut engine);
    for sizes in [&[][..], &SIZES[..]] {
        let pages = pdf_read::read(&print(&mut engine, Paper::A0, sizes)).pages;
        let said: Vec<String> = pages.iter().flat_map(|p| p.texts.clone()).collect();
        let said = said.join(" ");
        for word in ["Volant", "Finta", "Controfinta", "Cinturino"] {
            assert!(said.contains(word), "{word}: {sizes:?}");
        }
    }
}

/// In a seam, and the piece it is basted on: down the side of a skirt and past a dart of a bodice on
/// the front, round an armhole on the bodice, down a centre front.
#[test]
fn a_seam_has_it_between_its_two_sides() {
    for (name, curve, pair, closed, on, tapers) in [
        ("gonna-guidata", CurveId(2), true, false, 0, 1),
        ("abito", CurveId(14), true, false, 2, 1),
        // From the waist to the armhole.
        ("abito", CurveId(3), true, false, 0, 2),
        ("corpetto-manica", CurveId(2), true, true, 0, 0),
        ("abito-lungo", CurveId(2), true, true, 0, 0),
        ("abito-lungo", CurveId::CENTRE_FRONT, false, false, 2, 1),
    ] {
        for size in SIZES {
            let what = format!("{name} {size}, {curve:?}");
            let mut engine = load(name, size);
            let bare = view(&engine).clone();
            flounce(&mut engine, curve, Some((80.0, 2.0)));
            assert_eq!(why(&engine), None, "{what}");
            let own = engine.scene().pattern.flounces().held().expect("one");
            assert!(own.in_seam, "{what}");
            assert_eq!((own.pair, own.piece.closed), (pair, closed), "{what}");
            let tapered = own.piece.tapered;
            assert_eq!(tapered.iter().filter(|t| **t).count(), tapers, "{what}");
            if tapers == 1 {
                // The one on the hem, the lower, is cut square.
                let y = |last: bool| {
                    let part = if last { own.piece.parts().len() - 1 } else { 0 };
                    let notches = own.piece.notches(part);
                    let origin = notches[if last { notches.len() - 1 } else { 0 }].origins[0];
                    let host = own.host[origin.stretch as usize];
                    let id = engine
                        .scene()
                        .pattern
                        .seam_pieces()
                        .nth(host.piece as usize);
                    let pieces = &view(&engine).pieces;
                    let piece = pieces.iter().find(|p| Some(p.id) == id).expect("a piece");
                    let line = points(&engine, piece.edges[host.edge as usize].span);
                    let start = host.printed_at(origin.along_mm) < 0.5 * host.printed_mm;
                    line[if start { 0 } else { line.len() - 1 }].y
                };
                assert_eq!(tapered[0], y(false) < y(true), "{what}");
            }

            // As long as the shorter of the two sides, seam by seam.
            let table = engine.scene().pattern.seams();
            let shorter = own.seams.iter().map(|&s| {
                let seam = &table.seams[s as usize];
                let [a, b] = [0, 1].map(|k| seam.len_mm[k] / seam.fullness[k]);
                a.min(b)
            });
            let long: f64 = shorter.sum();
            let rings: f64 = own.piece.parts().iter().map(|p| p.len_mm).sum();
            assert!((rings - long).abs() < 1.0, "{what}: {rings} of {long}");
            // On one side alone, of the piece that is meant.
            assert!(own.host.iter().any(|h| h.piece == on), "{what}");
            assert!(own.host.iter().all(|h| h.reversed), "{what}");
            assert_eq!(own.sewn_edges().count(), own.host.len(), "{what}");

            // Basted right before the first of its seams is sewn.
            let shown = view(&engine);
            let sewing = &shown.sewing;
            let at = sewing
                .iter()
                .position(|s| s.kind == SewingStepKind::Flounce);
            let sews = |s: &SewingStepView| {
                let (seam, all) = (SewingStepKind::Seam, s.label..s.label + s.count);
                let gathered = SewingStepKind::Gathered;
                let joins = [seam, gathered, SewingStepKind::Close].contains(&s.kind);
                joins && own.seams.iter().any(|seam| all.contains(seam))
            };
            let first = sewing.iter().position(sews);
            assert_eq!(at.map(|i| i + 1), first, "{what}");

            // The garment is cut as without it.
            for (now, then) in shown.pieces.iter().zip(&bare.pieces) {
                for (now, then) in now.edges.iter().zip(&then.edges) {
                    let off = now.allowance_mm - then.allowance_mm;
                    assert!(off.abs() < 1e-9, "{what}: a margin {off} wider");
                }
                assert_eq!(now.cut_line.count, then.cut_line.count, "{what}");
            }
            let extras = shown.extras.iter();
            let rings = extras.filter(|e| e.kind == ExtraKind::Flounce).count();
            assert_eq!(rings, own.piece.parts().len(), "{what}");
        }
    }
}

/// How far down its piece an edge is as it hangs on the table: 0 at the top, 1 at the bottom.
fn down_its_piece(engine: &Engine, piece: u32, edge: u32) -> f64 {
    let id = engine.scene().pattern.seam_pieces().nth(piece as usize);
    let own = view(engine).pieces.iter().find(|p| Some(p.id) == id);
    let own = own.expect("a piece");
    let all = own.edges.iter().flat_map(|e| points(engine, e.span));
    let (top, bottom) = all.fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
    let line = points(engine, own.edges[edge as usize].span);
    (line[line.len() / 2].y - top) / (bottom - top)
}

/// Where a seam is along the bottom of one piece and along the top of the other, as at a waist, the
/// flounce hangs from the first, over the second: from the second it would stand up, with its wrong
/// side out. Every line of every golden garment that can have one.
#[test]
fn at_a_waist_it_hangs_from_the_piece_above() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let names = std::fs::read_dir(dir).expect("the golden garments");
    let names = names.filter_map(|e| e.ok()?.file_name().into_string().ok());
    let mut names: Vec<String> = names.filter(|n| !n.contains('.')).collect();
    names.sort();
    let mut waists = Vec::new();
    for name in &names {
        let mut engine = load(name, 44);
        let curves: Vec<CurveId> = engine.document().lines.curves().map(|c| c.id).collect();
        for curve in curves {
            flounce(&mut engine, curve, Some((50.0, 1.5)));
            let pattern = &engine.scene().pattern;
            let own = pattern.flounces().held().filter(|r| r.in_seam);
            for (host, &seam) in own.iter().flat_map(|own| own.host.iter().zip(&own.seams)) {
                let sides = pattern.seams().seams[seam as usize].sides;
                let other = sides
                    .iter()
                    .find(|s| (s.piece, s.edge) != (host.piece, host.edge));
                let Some(other) = other else { continue };
                let low = down_its_piece(&engine, host.piece, host.edge);
                let below = down_its_piece(&engine, other.piece, other.edge);
                assert!(!(low < 0.15 && below > 0.85), "{name} {curve:?}: stands up");
                if low > 0.85 && below < 0.15 && !waists.contains(&(name.clone(), curve)) {
                    waists.push((name.clone(), curve));
                }
            }
            flounce(&mut engine, curve, None);
        }
    }
    // The other waists stop at the centre of the body, or have a button or a band.
    assert_eq!(waists, [("abito-monospalla".to_owned(), CurveId(4))]);
    for size in SIZES {
        let mut engine = load("abito-monospalla", size);
        flounce(&mut engine, CurveId(4), Some((50.0, 1.5)));
        let own = engine.scene().pattern.flounces().held().expect("one");
        assert!(own.piece.closed && own.host.len() > 2, "{size}");
        for host in &own.host {
            let low = down_its_piece(&engine, host.piece, host.edge);
            assert!(low > 0.85, "{size}: {low}");
        }
        // Basted when the pieces it hangs from are sewn to each other, before the waist is sewn.
        let hosts: Vec<u32> = own.host.iter().map(|h| h.piece).collect();
        let sewing = &view(&engine).sewing;
        let at = sewing
            .iter()
            .position(|s| s.kind == SewingStepKind::Flounce);
        let (before, after) = sewing.split_at(at.expect("a step"));
        let table = &engine.scene().pattern.seams().seams;
        for seam in table {
            let on = |all: bool| {
                let mut sides = seam.sides.iter().map(|s| hosts.contains(&s.piece));
                if all {
                    sides.all(|h| h)
                } else {
                    sides.any(|h| h)
                }
            };
            let sews = |s: &SewingStepView| {
                let joins = !matches!(s.kind, SewingStepKind::Hem | SewingStepKind::Flounce);
                joins && (s.label..s.label + s.count).contains(&seam.label)
            };
            if on(true) {
                assert!(before.iter().any(sews), "{size}: {}", seam.label);
            } else if on(false) {
                assert!(after.iter().any(sews), "{size}: {}", seam.label);
            }
        }
    }
}
