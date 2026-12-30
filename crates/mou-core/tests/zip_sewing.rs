//! When a zip is put in, where it may stop, and what the cover says of it (review of the zip of
//! 2026-12-23): its step comes after every seam that arrives at the open stretch, a nested
//! print says each size its own steps, no scrap of seam is left beside it, a pair drawn on the
//! right opens on the right, and a zip without room takes the place of no other.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use mou_core::scene::closures::ClosureEdge;
use mou_core::scene::curves::path_point_anchor;
use mou_core::{
    Closure, ClosureFrom, ClosureKind, ClosureLevel, ClosureNote, ClosurePlace, ClosureProblem,
    ClosureView, Command, Copies, CurveId, CurveKind, EdgeKey, Edit, EditLabel, Engine, GestureId,
    Mode, NodeId, Paper, PieceId, SewingStepKind, SewingStepView,
};
use mou_pattern::seams::SeamKind;

const BACK: CurveId = CurveId::CENTRE_BACK;
/// A zip stays this far from the end of its seam, or opens it to the end, mm.
const CLEAR_MM: f64 = 20.0;

type Asked = (CurveId, ClosureFrom, Option<f64>);

fn golden(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The dress with the pieces of the skirt made before those of the bodice: the seams of the
/// waist come after both sides, and after the first centre.
fn skirt_first() -> String {
    let mut doc: serde_json::Value = serde_json::from_str(&golden("abito")).expect("json");
    let pieces = doc["pieces"].as_array_mut().expect("pieces");
    let ids: Vec<_> = pieces.iter().map(|p| p["id"].clone()).collect();
    pieces.rotate_left(2);
    for (piece, id) in pieces.iter_mut().zip(ids) {
        piece["id"] = id;
    }
    doc.to_string()
}

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn open(json: String, size: u32, zips: &[Asked]) -> Engine {
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    for &(curve, from, mm) in zips {
        put(&mut engine, curve, from, mm);
    }
    settle(&mut engine);
    engine
}

fn put(engine: &mut Engine, curve: CurveId, from: ClosureFrom, mm: Option<f64>) {
    let closure = Some(Closure {
        from,
        mm,
        kind: ClosureKind::Zip,
    });
    engine.submit(Command::Edit {
        edit: Edit::SetClosure { curve, closure },
        gesture: None,
    });
}

fn shown(engine: &Engine, curve: CurveId) -> ClosureView {
    let closures = &engine.scene().pattern.view().closures;
    let own = closures.iter().find(|c| c.curve == curve);
    *own.unwrap_or_else(|| panic!("no closure along {curve:?}"))
}

/// All the pages of the cover, and the words of the zips on the sheets.
fn print(engine: &mut Engine, sizes: &[u32]) -> (String, Vec<String>) {
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let pdf = engine.take_export();
    assert!(pdf.starts_with(b"%PDF-"), "a PDF");
    let pdf = pdf_read::read(&pdf);
    let sheet = |t: &String| t.contains(" \u{B7} foglio ");
    let covers = pdf.pages.iter().take_while(|p| !p.texts.iter().any(sheet));
    let covers = covers.count();
    let texts = |pages: &[pdf_read::Page]| -> Vec<String> {
        pages.iter().flat_map(|p| p.texts.clone()).collect()
    };
    let mut words = texts(&pdf.pages[covers..]);
    words.retain(|t| t.starts_with("cerniera"));
    (texts(&pdf.pages[..covers]).join(" "), words)
}

fn cover(engine: &mut Engine, sizes: &[u32]) -> String {
    print(engine, sizes).0
}

fn has(said: &str, what: &str) {
    assert!(said.contains(what), "no \"{what}\" in: {said}");
}

fn garments() -> Vec<String> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("tests/golden")
        .filter_map(Result::ok)
        .filter(|e| e.path().join("project.json").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn sewn_lines(engine: &Engine) -> Vec<CurveId> {
    let seams = engine.scene().pattern.seams().seams.iter();
    let mut lines: Vec<u32> = seams
        .filter(|s| s.kind == SeamKind::Join)
        .map(|s| s.curve)
        .collect();
    lines.sort_unstable();
    lines.dedup();
    lines.into_iter().map(CurveId).collect()
}

/// The seams with an end on the stretch that closure `k` and its group leave open, ends included,
/// read from the pieces themselves.
fn arriving(engine: &Engine, k: u32) -> Vec<u32> {
    let scene = &engine.scene().pattern;
    let pieces: Vec<PieceId> = scene.seam_pieces().collect();
    // The vertices of the cut at the two ends of an edge, in the order of the outline.
    let ends = |piece: u32, edge: u32| {
        let mesh = scene.mesh(pieces[piece as usize]).expect("a mesh");
        let arc = &mesh.rim_arcs[edge as usize];
        [arc.rim.start, arc.rim.end].map(|k| {
            let v = mesh.rim[k as usize % mesh.rim.len()];
            mesh.source[v as usize]
        })
    };
    let table = scene.seams();
    let mut on = Vec::new();
    let set = scene.closures();
    let own = |e: &&ClosureEdge| set.closures[e.closure as usize].group == k;
    for e in set.edges.iter().filter(own) {
        let Some([a, b]) = e.open_mm else { continue };
        let side = table.seams[e.seam as usize].sides.iter();
        let side = side
            .enumerate()
            .find(|(_, s)| (s.piece, s.edge) == (e.piece, e.edge));
        let len = table.seams[e.seam as usize].len_mm[side.expect("a side").0];
        let [first, last] = ends(e.piece, e.edge);
        on.extend((a < 1e-3).then_some(first));
        on.extend((b > len - 1e-3).then_some(last));
    }
    let seams = (0..).zip(&table.seams);
    seams
        .filter(|(_, s)| {
            let sides = s.sides.iter().filter(|s| !s.twin);
            sides
                .flat_map(|s| ends(s.piece, s.edge))
                .any(|v| on.contains(&v))
        })
        .map(|(s, _)| s)
        .collect()
}

/// Every step that sews a seam arriving at a zip comes before that zip, on the table, and each
/// zip is there once. A garment with two (a fly, and a zip at the side) has an order for each:
/// the centre may well be sewn after the zip at the side, which it does not touch.
fn check_table(engine: &Engine, what: &str) {
    let steps = &engine.scene().pattern.view().sewing;
    let of_zip = |s: &SewingStepView| matches!(s.kind, SewingStepKind::Zip | SewingStepKind::Fly);
    let mut zips = 0;
    for (k, c) in (0..).zip(&engine.scene().pattern.closures().closures) {
        if c.problem.is_some() || c.group != k {
            continue;
        }
        zips += 1;
        let own: Vec<usize> = (0..steps.len())
            .filter(|&i| of_zip(&steps[i]) && steps[i].closure == Some(k))
            .collect();
        let [zip] = own[..] else {
            panic!("{what}: {} steps of zip {k}", own.len());
        };
        let seams = arriving(engine, k);
        for (i, step) in steps.iter().enumerate() {
            let sews = seams
                .iter()
                .any(|s| (step.label..step.label + step.count).contains(s));
            assert!(!sews || i < zip, "{what}: step {i} after the zip at {zip}");
        }
    }
    let all = steps.iter().filter(|s| of_zip(s)).count();
    assert_eq!(all, zips, "{what}: zips");
}

/// G1. The zip across the waist of a dress whose skirt was made first: both seams of the waist
/// that arrive at it are sewn before, on the side as at the centre back.
#[test]
fn a_zip_across_the_waist_waits_for_the_waist() {
    let side = [
        (CurveId(3), ClosureFrom::Start, None),
        (CurveId(14), ClosureFrom::Start, Some(150.0)),
    ];
    let back = [(BACK, ClosureFrom::Start, Some(500.0))];
    for zips in [&side[..], &back[..]] {
        let mut engine = open(skirt_first(), 44, zips);
        let said = cover(&mut engine, &[]);
        check_table(&engine, "the dress");
        let zip = said.find("Metti la cerniera").expect("a zip");
        // Dietro with Gonna dietro.
        let waist = said.find("Cuci K con K e L con L").expect("the waist");
        assert!(waist < zip, "{said}");
    }
}

/// G1, whatever the garment and the line: no seam that arrives at the open stretch is sewn
/// after the zip.
#[test]
fn no_seam_that_arrives_at_a_zip_is_sewn_after_it() {
    let mut zips = 0;
    for json in garments().iter().map(|n| golden(n)).chain([skirt_first()]) {
        let mut engine = open(json, 44, &[]);
        for curve in sewn_lines(&engine) {
            for mm in [Some(120.0), None] {
                put(&mut engine, curve, ClosureFrom::Start, mm);
                settle(&mut engine);
                if shown(&engine, curve).problem.is_none() {
                    let what = format!("{curve:?} {mm:?}");
                    check_table(&engine, &what);
                    zips += 1;
                }
            }
            engine.submit(Command::Edit {
                edit: Edit::SetClosure {
                    curve,
                    closure: None,
                },
                gesture: None,
            });
            settle(&mut engine);
        }
    }
    assert!(zips > 60, "{zips}");
}

/// The fly of the trousers as they are sewn: the front of the crotch up to the stop, then the fly
/// on the two fronts while the back is still open and they lie flat, then the rest of the
/// crotch, then the waistband that covers its top. On the table and on the cover.
#[test]
fn the_fly_goes_in_before_the_back_is_closed() {
    let mut engine = open(golden("pantaloni-patta"), 44, &[]);
    check_table(&engine, "the trousers");
    let pattern = &engine.scene().pattern;
    let steps = &pattern.view().sewing;
    let at = |kind| steps.iter().position(|s| s.kind == kind).expect("a step");
    let (fly, band) = (at(SewingStepKind::Fly), at(SewingStepKind::Band));
    let sewn = |curve: CurveId| -> Vec<usize> {
        let seams = (0..).zip(&pattern.seams().seams);
        let on = seams.filter(|(_, s)| s.curve == curve.0);
        on.map(|(k, _)| {
            let own = |s: &SewingStepView| (s.label..s.label + s.count).contains(&k);
            let step = steps.iter().position(own);
            step.expect("a step")
        })
        .collect()
    };
    // The centre front goes on under the crotch, on the back piece.
    let [front, under] = sewn(CurveId::CENTRE_FRONT)[..] else {
        panic!("the seams of the centre front");
    };
    assert!(front < fly && fly < under && under < band, "{steps:?}");
    assert!(sewn(BACK).iter().all(|&i| fly < i && i < band), "{steps:?}");
    let said = cover(&mut engine, &[]);
    let order = [
        "cuci A con A dal basso fino al cerchietto",
        "Cuci I con I, solo sul davanti destro",
        "cuci F con F",
        "cuci G con G",
        "Cuci H con H",
    ];
    let order = order.map(|what| said.find(what).unwrap_or_else(|| panic!("{what}: {said}")));
    assert!(order.is_sorted(), "{order:?}: {said}");
}

/// G2. 36 cm down the back of the dress: at 38 and 46 the zip goes over the waist, at 54 it
/// stops above it. Each has its own steps, and none is told those of another.
#[test]
fn sizes_that_open_other_seams_have_their_own_steps() {
    let zips = [(BACK, ClosureFrom::Start, Some(360.0))];
    let mut engine = open(golden("abito"), 46, &zips);
    let (said, words) = print(&mut engine, &[38, 46, 54]);
    // The skirt, which is sewn whole at 54, says for whom it opens.
    let skirt = "cerniera, 36 cm, taglie 38 e 46";
    assert!(words.iter().any(|w| w == skirt), "{words:?}");
    has(
        &said,
        "Taglie 38 e 46: va al centro dietro, nelle cuciture I e O, dall'alto fino al \
         cerchietto. Taglia 54: va al centro dietro, nella cucitura I, dall'alto fino al \
         cerchietto.",
    );
    has(
        &said,
        "7. Taglie 38 e 46: non cucire I: resta tutta aperta per la cerniera. Taglia 54: \
         unisci le due met\u{E0}: cuci I con I dal basso fino al cerchietto della tua taglia; \
         sopra resta aperto per la cerniera. 8. Taglie 38 e 46: unisci le due met\u{E0}: cuci O \
         con O dal basso fino al cerchietto della tua taglia; sopra resta aperto per la \
         cerniera. Taglia 54: unisci le due met\u{E0}: cuci O con O. 9. Taglie 38 e 46: metti la \
         cerniera di 36 cm in I e O: imbastisci",
    );
    has(
        &said,
        "togli l'imbastitura. Taglia 54: metti la cerniera di 32 cm in I, allo stesso modo: \
         cucila lungo i due lati e di traverso in fondo. 10. Rifinisci lo scollo e i giri manica",
    );
    // The same words for every size where they are true for every size.
    let zips = [(BACK, ClosureFrom::Start, Some(370.0))];
    let mut engine = open(golden("abito"), 46, &zips);
    let said = cover(&mut engine, &[38, 46, 54]);
    assert!(!said.contains("Taglie 38 e 46"), "{said}");
    has(&said, "7. Non cucire I: resta tutta aperta");
}

/// M2. The lengths of the review, that left 0.5 to 5 mm of seam beyond the zip.
#[test]
fn no_scrap_of_seam_is_left_beyond_a_zip() {
    for (name, size, curve, from) in [
        ("pantaloni", 38, BACK, ClosureFrom::End),
        ("pantaloni", 38, CurveId::CENTRE_FRONT, ClosureFrom::End),
        ("corpetto-manica-lunga", 46, CurveId(13), ClosureFrom::Start),
    ] {
        let mut engine = open(golden(name), size, &[(curve, from, Some(330.0))]);
        let c = shown(&engine, curve);
        let left = c.seam_mm - c.span_mm[1];
        assert!(
            left < 1e-6 || left > CLEAR_MM - 1e-6,
            "{name} {size}: {left:.1} mm left of {c:?}"
        );
        assert_eq!(c.note, Some(ClosureNote::Moved), "{name}: {c:?}");
        let total = c.span_mm[1] - c.span_mm[0];
        assert!(f64::from(c.label_cm) * 10.0 <= total + 0.011, "{c:?}");
        let said = cover(&mut engine, &[]);
        has(
            &said,
            &format!("Ti serve una cerniera di {} cm", c.label_cm),
        );
    }
}

/// P7. A zip that comes within 20 mm of the end of its seam opens it all, if the end is on the
/// free border: moved back, it would leave a scrap for the machine to sew at the waist.
#[test]
fn a_zip_opens_the_seam_up_to_the_free_border() {
    // The centre back of the trousers from the crotch, 350.5 mm to the waist.
    let zips = [(BACK, ClosureFrom::End, Some(330.0))];
    let mut engine = open(golden("pantaloni"), 38, &zips);
    let c = shown(&engine, BACK);
    assert!(c.seam_mm - (c.span_mm[0] + 330.0) < CLEAR_MM, "{c:?}");
    assert!((c.span_mm[1] - c.seam_mm).abs() < 1e-6, "{c:?}");
    assert!(c.reaches[1], "{c:?}");
    assert_eq!(c.note, Some(ClosureNote::Moved), "{c:?}");
    let said = cover(&mut engine, &[]);
    has(
        &said,
        &format!("Ti serve una cerniera di {} cm", c.label_cm),
    );
}

/// M2, for every line of every garment and lengths up to its own: beyond a stop there are 20 mm
/// of seam or none, on both sides of it.
#[test]
fn a_stop_is_clear_of_the_end_of_its_seam() {
    let mut zips = 0;
    for name in garments() {
        for size in [38, 46] {
            let mut engine = open(golden(&name), size, &[]);
            for curve in sewn_lines(&engine) {
                for from in [ClosureFrom::Start, ClosureFrom::End] {
                    put(&mut engine, curve, from, None);
                    settle(&mut engine);
                    let whole = shown(&engine, curve);
                    if whole.problem.is_some() {
                        continue;
                    }
                    for short in [3.0, 12.0, 19.0, 28.0] {
                        // In whole steps, as a command writes them.
                        let mm = ((whole.seam_mm - whole.span_mm[0] - short) / 10.0).round() * 10.0;
                        if mm < 10.0 {
                            continue;
                        }
                        put(&mut engine, curve, from, Some(mm));
                        settle(&mut engine);
                        let c = shown(&engine, curve);
                        if c.problem.is_some() {
                            continue;
                        }
                        let left = c.seam_mm - c.span_mm[1];
                        assert!(
                            left < 1e-6 || left > CLEAR_MM - 1e-6,
                            "{name} {size} {from:?} {mm}: {left:.1} mm left of {c:?}"
                        );
                        zips += 1;
                    }
                }
            }
        }
    }
    assert!(zips > 200, "{zips}");
}

/// L4. With the mirror off a piece cut twice can be drawn on the right of the body: the zip is
/// on the right, in the words of the cover and on the piece.
#[test]
fn a_pair_drawn_on_the_right_opens_on_the_right() {
    let mut engine = open(golden("abito-monospalla"), 44, &[]);
    assert!(!engine.document().symmetry, "drawn on both sides");
    let scene = engine.scene();
    let x_of = |curve: CurveId| {
        let path = &scene.curves.get(curve).expect("a line").path().path.points;
        let anchor = path_point_anchor(scene.body.topology(), &path[path.len() / 2]);
        let point = scene.body.surface_point(anchor.expect("on the body"));
        let surface = scene.body.surface();
        point
            .expect("on the body")
            .position(surface.topo, surface.pos)
            .x
    };
    let sides: Vec<(CurveId, f32)> = sewn_lines(&engine)
        .into_iter()
        .map(|c| (c, x_of(c)))
        .collect();
    println!("{sides:?}");
    for piece in engine.scene().pattern.seam_pieces().collect::<Vec<_>>() {
        engine.submit(Command::Edit {
            edit: Edit::SetPieceCopies {
                id: piece,
                copies: Copies::MirroredPair,
            },
            gesture: None,
        });
    }
    settle(&mut engine);
    let mut seen = [0; 2];
    for (curve, x) in sides {
        if x.abs() < 20.0 {
            continue;
        }
        let right = x < 0.0;
        put(&mut engine, curve, ClosureFrom::Start, Some(150.0));
        settle(&mut engine);
        let place = shown(&engine, curve).place;
        let (wants, side, other) = if right {
            (ClosurePlace::Right, "destro", "sinistra")
        } else {
            (ClosurePlace::Left, "sinistro", "destra")
        };
        assert_eq!(place, wants, "{curve:?} at {x} mm");
        let said = cover(&mut engine, &[]);
        has(
            &said,
            &format!("solo sul lato {side} di chi indossa il capo"),
        );
        has(
            &said,
            &format!("A {other} la stessa cucitura si chiude tutta."),
        );
        seen[usize::from(right)] += 1;
        engine.submit(Command::Undo {});
        settle(&mut engine);
    }
    assert!(seen[1] > 0, "{seen:?}");
}

/// L5. A line of the user along the centre back, too short for a zip: the zip of the centre,
/// on the same seams, stays.
#[test]
fn a_zip_without_room_leaves_the_seam_to_another() {
    let engine = open(golden("gonna-guidata"), 44, &[]);
    let scene = engine.scene();
    let topo = scene.body.topology();
    let back = &scene.mirror.centre_paths()[1].points;
    let seam = scene.pattern.seams().seams.iter().find(|s| s.sides[1].twin);
    let k = seam.expect("the back").sides[0].piece as usize;
    let id = scene.pattern.seam_pieces().nth(k).expect("a piece");
    let mesh = scene.pattern.mesh(id).expect("the back");
    let on: Vec<_> = back.iter().filter(|p| mesh.points.contains(p)).collect();
    let anchors: Vec<_> = on[3..]
        .iter()
        .map(|p| path_point_anchor(topo, p).expect("on the body"))
        .collect();
    let line = CurveId(90);
    // The longest line along the seam, from its top, that has no room for a zip.
    let mut kept = None;
    for count in 2..anchors.len() {
        let mut engine = open(golden("gonna-guidata"), 44, &[]);
        let ids: Vec<NodeId> = (900..).map(NodeId).take(count).collect();
        for (&id, &at) in ids.iter().zip(&anchors) {
            engine
                .apply_line_edit(Edit::AddNode { id, at }, None, EditLabel::DrawLine)
                .expect("a node");
        }
        let edit = Edit::AddCurve {
            id: line,
            kind: CurveKind::Geodesic,
            nodes: ids,
        };
        engine
            .apply_line_edit(edit, None, EditLabel::DrawLine)
            .expect("a line");
        put(&mut engine, line, ClosureFrom::Start, None);
        settle(&mut engine);
        let c = shown(&engine, line);
        if c.problem != Some(ClosureProblem::NoRoom) {
            break;
        }
        kept = Some(engine);
    }
    let mut both = kept.expect("a line without room");
    put(&mut both, BACK, ClosureFrom::Start, Some(150.0));
    settle(&mut both);
    assert_eq!(
        shown(&both, line).problem,
        Some(ClosureProblem::NoRoom),
        "still too short"
    );
    let centre = shown(&both, BACK);
    assert_eq!((centre.problem, centre.label_cm), (None, 15), "{centre:?}");
    // Nor do lengths of an attempt stay on the one refused.
    let short = shown(&both, line);
    assert_eq!((short.span_mm, short.reaches), ([0.0; 2], [false; 2]));
}

/// L7. The cover says the margin along the zip, which is not that of the other seams; and it is
/// the one on the pieces, also where the user chose it.
#[test]
fn the_cover_says_the_margin_along_the_zip() {
    let side = CurveId(4);
    let mut engine = open(
        golden("gonna"),
        44,
        &[(side, ClosureFrom::Start, Some(200.0))],
    );
    let said = cover(&mut engine, &[]);
    has(
        &said,
        "Lungo la cerniera il margine di cucitura \u{E8} di 15 mm, gi\u{E0} compreso nella linea \
         di taglio.",
    );
    for piece in [0, 1] {
        engine.submit(Command::Edit {
            edit: Edit::SetEdgeAllowance {
                edge: EdgeKey {
                    piece: PieceId(piece),
                    curve: side,
                },
                mm: Some(22.5),
            },
            gesture: None,
        });
        settle(&mut engine);
        let said = cover(&mut engine, &[]);
        has(
            &said,
            if piece == 0 {
                "il margine di cucitura va da 15 a 22,5 mm"
            } else {
                "il margine di cucitura \u{E8} di 22,5 mm"
            },
        );
    }
    let mut engine = open(golden("gonna"), 44, &[]);
    assert!(!cover(&mut engine, &[]).contains("margine di cucitura"));
}

/// Found by hand: trousers with a zip from the waist and one at the ankle, both on the left. Each
/// says which it is, by the body and not by the end of its line; one alone says nothing.
#[test]
fn two_zips_on_a_side_say_which_is_the_upper_one() {
    // The side of the golden trousers: from the waist to the knee, then to the ankle.
    let (upper, lower) = (CurveId(2), CurveId(3));
    let at_waist = (upper, ClosureFrom::Start, Some(200.0));
    let at_ankle = (lower, ClosureFrom::End, Some(200.0));
    let levels = |json: String, zips: &[Asked]| {
        let engine = open(json, 44, zips);
        zips.iter()
            .map(|&(curve, ..)| {
                let c = shown(&engine, curve);
                assert_eq!((c.problem, c.place), (None, ClosurePlace::Left), "{c:?}");
                c.level
            })
            .collect::<Vec<_>>()
    };
    let both = [Some(ClosureLevel::Top), Some(ClosureLevel::Hem)];
    assert_eq!(levels(golden("pantaloni"), &[at_waist, at_ankle]), both);
    assert_eq!(levels(golden("pantaloni"), &[at_waist]), [None]);
    assert_eq!(levels(golden("pantaloni"), &[at_ankle]), [None]);
    // One at the centre back is at another place.
    let engine = open(
        golden("pantaloni"),
        44,
        &[at_waist, (BACK, ClosureFrom::End, Some(150.0))],
    );
    assert_eq!(shown(&engine, upper).level, None);
    assert_eq!(shown(&engine, BACK).level, None);

    // The same lines drawn from the other end.
    let mut doc: serde_json::Value = serde_json::from_str(&golden("pantaloni")).expect("json");
    for curve in doc["lines"]["curves"].as_array_mut().expect("curves") {
        if [2, 3].contains(&curve["id"].as_u64().expect("an id")) {
            curve["nodes"].as_array_mut().expect("nodes").reverse();
        }
    }
    let turned = [
        (upper, ClosureFrom::End, Some(200.0)),
        (lower, ClosureFrom::Start, Some(200.0)),
    ];
    assert_eq!(levels(doc.to_string(), &turned), both);
}
