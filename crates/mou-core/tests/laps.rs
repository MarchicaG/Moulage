//! The laps of the buttoned centres on the table (M8, `docs/plans/M8-bottoni.md`, T3): the cut
//! line with the strip, the buttons, the facing, the sheets, the fabric and the steps.

#[path = "common/lang.rs"]
mod lang;

use std::path::Path;

use glam::DVec2;
use mou_core::{
    CentreKind, Command, CurveId, EdgeKey, Edit, Engine, ExtraKind, FabricView, GestureId,
    LapProblem, Mode, PatternView, PieceId, SewingStepKind, Span,
};
use mou_pattern::lap::{LAP_FACING_IN_MM, LAP_MARGIN_MM};

const FRONT: CurveId = CurveId::CENTRE_FRONT;

fn load(name: &str) -> Engine {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(path).expect("a garment");
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn buttons(engine: &mut Engine, mm: Option<u8>) {
    engine.submit(Command::SetButtons {
        curve: FRONT,
        mm,
        gesture: GestureId(1),
    });
    settle(engine);
}

/// The centre front open, on every piece along it.
fn open(engine: &mut Engine) {
    let pieces = &view(engine).pieces;
    let along = pieces
        .iter()
        .filter(|p| p.edges.iter().any(|e| e.centre == Some(FRONT)));
    let along: Vec<_> = along.map(|p| p.id).collect();
    for piece in along {
        engine.submit(Command::Edit {
            edit: Edit::SetEdgeCentre {
                edge: EdgeKey {
                    piece,
                    curve: FRONT,
                },
                kind: Some(CentreKind::Open),
            },
            gesture: None,
        });
    }
    settle(engine);
}

fn view(engine: &Engine) -> &PatternView {
    engine.scene().pattern.view()
}

fn points(engine: &Engine, span: Span) -> Vec<DVec2> {
    let xy = engine.scene().pattern.geometry();
    let from = 2 * span.offset as usize;
    let own = &xy[from..from + 2 * span.count as usize];
    let point = |p: &[f32; 2]| DVec2::new(f64::from(p[0]), f64::from(p[1]));
    own.as_chunks::<2>().0.iter().map(point).collect()
}

fn length_mm(engine: &Engine) -> [f64; 2] {
    let Some(FabricView::Need {
        length_mm,
        interfacing_mm,
        ..
    }) = view(engine).fabric
    else {
        panic!("no fabric");
    };
    [length_mm, interfacing_mm.unwrap_or(0.0)]
}

/// How far `p` is from the closed line `line`.
fn off(p: DVec2, line: &[DVec2]) -> f64 {
    let near = |w: &[DVec2]| {
        let along = w[1] - w[0];
        let t = (p - w[0]).dot(along) / along.length_squared().max(1e-300);
        p.distance(w[0] + along * t.clamp(0.0, 1.0))
    };
    line.windows(2).map(near).fold(f64::INFINITY, f64::min)
}

#[test]
fn a_buttoned_front_has_its_lap_its_buttons_and_its_facing() {
    let mut engine = load("corpetto-piega");
    assert_eq!(view(&engine).laps, []);
    // Against the same front, open.
    open(&mut engine);
    let before = (view(&engine).extras.len(), length_mm(&engine));
    let table = view(&engine).table_mm;
    buttons(&mut engine, Some(12));

    let scene = &engine.scene().pattern;
    let set = scene.laps();
    assert_eq!(set.laps().len(), 1);
    assert_eq!(
        set.held().count(),
        set.laps().len(),
        "{:?}",
        view(&engine).laps
    );
    assert_eq!(set.parts().len(), set.laps().len());
    let ids: Vec<_> = scene.seam_pieces().collect();
    for (lap, shown) in set.laps().iter().zip(&view(&engine).laps) {
        let id = ids[lap.piece as usize];
        assert_eq!((shown.piece, shown.edge), (id, lap.edge));
        assert_eq!(shown.lap_mm.to_bits(), 15.0_f64.to_bits());
        assert!(lap.buttons.len() >= 2, "{:?}", lap.buttons_mm);
        assert_eq!(points(&engine, shown.buttons).len(), lap.buttons.len());
        assert_eq!(points(&engine, shown.holes).len(), 2 * lap.holes.len());
        assert!(shown.strip.count > 4);

        // The two fronts, one the mirror image of the other, centre on centre: from the edge of
        // one lap to that of the other the cut lines are one line.
        let outline = scene.opened(id).expect("a piece");
        let cut = scene.cut_line(id).expect("a cut line");
        let centre = outline.edge_points(lap.edge as usize);
        let (a, b) = (centre[0], centre[centre.len() - 1]);
        let along = (b - a).normalize();
        let inward = DVec2::new(along.y, -along.x);
        let depth = |p: DVec2| (p - a).dot(inward);
        let reach = 15.0 + LAP_MARGIN_MM;
        let mut there = 0;
        for &p in cut.points.iter().filter(|p| depth(**p) < 0.0) {
            assert!(depth(p) >= -reach - 0.01, "{}", depth(p));
            if depth(p) > -reach + 0.01 {
                let twin = p - inward * (2.0 * depth(p));
                assert!(off(twin, &cut.points) < 0.01, "{}", off(twin, &cut.points));
                there += 1;
            }
        }
        assert!(there >= 2, "{there}");
        for (at, hole) in lap.buttons.iter().zip(&lap.holes) {
            assert!(depth(*at).abs() < 0.01);
            assert!((depth(hole[0]) - 12.0).abs() < 0.01 && (depth(hole[1]) + 3.0).abs() < 0.01);
        }
    }

    let extras = &view(&engine).extras;
    assert_eq!(extras.len(), before.0 + set.parts().len());
    let facing = extras.iter().find(|e| e.kind == ExtraKind::FrontFacing);
    let facing = facing.expect("the facing of the front");
    assert!(
        facing.name.starts_with("Paramontura davanti"),
        "{}",
        facing.name
    );
    assert!((facing.height_mm - 15.0 - LAP_FACING_IN_MM).abs() < 1e-9);
    let after = length_mm(&engine);
    let grown = view(&engine).table_mm;
    assert!(
        grown[0] > table[0] || grown[1] > table[1],
        "{table:?} {grown:?}"
    );
    // The facing may lie beside the front: the fabric is never less.
    assert!(
        after[0] >= before.1[0] && after[1] > before.1[1],
        "{before:?} {after:?}"
    );

    let steps: Vec<_> = view(&engine).sewing.iter().map(|s| s.kind).collect();
    let at = |kind| steps.iter().position(|&s| s == kind);
    let lap = at(SewingStepKind::Lap).expect("a step");
    assert!(steps[..lap].contains(&SewingStepKind::Seam), "{steps:?}");
    assert!(
        at(SewingStepKind::Hem).is_none_or(|hem| lap < hem),
        "{steps:?}"
    );
    assert_eq!(steps.last(), Some(&SewingStepKind::Buttons));
}

#[test]
fn without_buttons_the_table_is_as_before() {
    let mut engine = load("corpetto-piega");
    let shown = |engine: &Engine| {
        let mut view = view(engine).clone();
        view.revision = 0;
        (view, engine.scene().pattern.geometry().to_vec())
    };
    let before = shown(&engine);
    buttons(&mut engine, Some(12));
    assert_ne!(shown(&engine), before);
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(shown(&engine), before);
}

#[test]
fn the_margin_of_the_centre_does_not_move_its_lap() {
    let mut engine = load("corpetto-piega");
    buttons(&mut engine, Some(12));
    let laps = view(&engine).laps.clone();
    let edge = EdgeKey {
        piece: laps[0].piece,
        curve: FRONT,
    };
    engine.submit(Command::Edit {
        edit: Edit::SetEdgeAllowance {
            edge,
            mm: Some(20.0),
        },
        gesture: None,
    });
    settle(&mut engine);
    assert_eq!(view(&engine).laps[0].problem, None::<LapProblem>);
    assert_eq!(view(&engine).laps[0].strip.count, laps[0].strip.count);
}

#[test]
fn a_row_goes_on_across_the_waist_of_a_dress() {
    let mut engine = load("abito");
    buttons(&mut engine, Some(15));
    let laps = engine.scene().pattern.laps().laps();
    let row: Vec<_> = laps.iter().map(|l| (l.row, l.problem)).collect();
    assert_eq!(row, [(0, None); 2]);
    let edges = view(&engine);
    // From the top down: the bodice has the first button, the skirt the last.
    let len = |piece: u32| {
        let lap = laps.iter().find(|l| l.piece == piece).expect("a lap");
        let id = engine.scene().pattern.seam_pieces().nth(piece as usize);
        let piece = edges.pieces.iter().find(|p| Some(p.id) == id);
        piece.expect("a piece").edges[lap.edge as usize].len_mm
    };
    let top = laps
        .iter()
        .position(|l| {
            l.buttons_mm
                .first()
                .is_some_and(|b| (b - 17.5).abs() < 1e-6)
        })
        .expect("the first button");
    let long = len(laps[top].piece);
    let mut all = laps[top].buttons_mm.clone();
    all.extend(laps[1 - top].buttons_mm.iter().map(|b| b + long));
    assert!(all.is_sorted());
    let steps: Vec<_> = all.windows(2).map(|w| w[1] - w[0]).collect();
    println!("{all:?} {steps:?}");
    assert!(all.iter().all(|b| (b - long).abs() >= 15.0 - 1e-6));
    let whole = long + len(laps[1 - top].piece);
    let last = whole - all[all.len() - 1];
    assert!((100.0 - 1e-6..200.0).contains(&last), "{last}");
    let count = |kind| {
        let steps = view(&engine).sewing.iter();
        steps
            .filter(|s| s.kind == kind)
            .map(|s| s.count)
            .collect::<Vec<_>>()
    };
    assert_eq!(count(SewingStepKind::Lap), [2]);
    assert_eq!(count(SewingStepKind::Buttons), [2]);
}

#[test]
fn the_facing_of_the_neckline_is_cut_in_one_with_that_of_the_front() {
    let mut engine = load("corpetto-piega");
    engine.submit(Command::Edit {
        edit: Edit::SetFacing {
            curve: CurveId(0),
            mm: Some(60.0),
        },
        gesture: None,
    });
    settle(&mut engine);
    let apart = engine.scene().pattern.facings().parts().len();
    buttons(&mut engine, Some(12));
    let scene = &engine.scene().pattern;
    let [front] = scene.laps().parts() else {
        panic!("{:?}", view(&engine).laps);
    };
    // The border, the bottom, the inner edge, the shoulder, the neckline.
    assert_eq!(front.piece.edges.len(), 5);
    assert_eq!(scene.facings().parts().len(), apart - 1);
    let extras = &view(&engine).extras;
    let kinds: Vec<_> = extras.iter().map(|e| e.kind).collect();
    let mut want = vec![ExtraKind::Facing; apart - 1];
    want.push(ExtraKind::FrontFacing);
    assert_eq!(kinds, want);
    let labels = [view(&engine).facings[0].label, view(&engine).laps[0].label];
    assert_eq!(labels[1], labels[0] + 1);
    // Taken off, everything goes back.
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(engine.scene().pattern.facings().parts().len(), apart);
    assert_eq!(engine.scene().pattern.laps().parts().len(), 0);
}

/// Every golden garment, buttoned in front and at the back: a row holds whole or not at all, and
/// a piece without its lap still has a cut line, as with the centre open.
#[test]
fn a_row_holds_whole_or_the_centre_is_as_open() {
    let mut seen = [0, 0];
    for name in [
        "abito",
        "abito-lungo",
        "corpetto-manica",
        "corpetto-piega",
        "gonna-piega",
        "gonna-ruota",
        "pantaloni",
        "tuta",
    ] {
        for curve in [FRONT, CurveId::CENTRE_BACK] {
            let mut engine = load(name);
            engine.submit(Command::SetButtons {
                curve,
                mm: Some(30),
                gesture: GestureId(1),
            });
            settle(&mut engine);
            let scene = &engine.scene().pattern;
            let ids: Vec<_> = scene.seam_pieces().collect();
            let laps = scene.laps().laps().to_vec();
            println!(
                "{name} {curve:?} {:?}",
                laps.iter().map(|l| l.problem).collect::<Vec<_>>()
            );
            for lap in &laps {
                assert_eq!(lap.problem, laps[lap.row as usize].problem, "{name}");
                assert_eq!(lap.buttons.len(), lap.buttons_mm.len());
            }
            seen[0] += laps.iter().filter(|l| l.problem.is_none()).count();
            let refused = laps.iter().filter(|l| l.problem.is_some());
            let refused = refused.map(|l| ids[l.piece as usize]);
            // Not a piece that kept straight along the centre folds over (the rise of trousers).
            let folded = |id| {
                let mut pieces = view(&engine).pieces.iter();
                pieces.any(|p| p.id == id && p.refused.is_some())
            };
            let refused: Vec<_> = refused.filter(|&id| !folded(id)).collect();
            let cut = |engine: &Engine, id| {
                let cut = engine.scene().pattern.cut_line(id);
                cut.expect("a cut line").points.clone()
            };
            let before: Vec<_> = refused.iter().map(|&id| cut(&engine, id)).collect();
            seen[1] += refused.len();
            for &piece in &refused {
                engine.submit(Command::Edit {
                    edit: Edit::SetEdgeCentre {
                        edge: EdgeKey { piece, curve },
                        kind: Some(CentreKind::Open),
                    },
                    gesture: None,
                });
            }
            settle(&mut engine);
            for (&id, before) in refused.iter().zip(&before) {
                assert!(!before.is_empty(), "{name}");
                assert!(!cut(&engine, id).is_empty(), "{name}");
            }
        }
    }
    println!("{seen:?}");
    assert!(seen[0] > 0);
}

/// Buttons down to the waist of a dress whose skirt has its centre sewn: the row stops at that
/// seam, which takes the two fronts one over the other. So they are finished before it, and the
/// last button is just above it.
#[test]
fn a_row_that_stops_at_the_waist_is_finished_before_its_seam() {
    let mut engine = load("abito");
    let skirt = PieceId(2);
    buttons(&mut engine, Some(15));
    engine.submit(Command::Edit {
        edit: Edit::SetEdgeCentre {
            edge: EdgeKey {
                piece: skirt,
                curve: FRONT,
            },
            kind: Some(CentreKind::Seam),
        },
        gesture: None,
    });
    settle(&mut engine);
    let laps = engine.scene().pattern.laps();
    let [lap] = laps.laps() else {
        panic!("{:?}", laps.laps());
    };
    assert_eq!(lap.problem, None);
    let [None, Some(waist)] = lap.caught else {
        panic!("{:?}", lap.caught);
    };
    let steps = &view(&engine).sewing;
    let lap_at = steps.iter().position(|s| s.kind == SewingStepKind::Lap);
    let sewn = |s: &mou_core::SewingStepView| {
        use SewingStepKind::{Close, Gathered, Seam};
        matches!(s.kind, Seam | Gathered | Close) && (s.label..s.label + s.count).contains(&waist)
    };
    let waist_at = steps.iter().position(sewn).expect("the waist is sewn");
    assert!(lap_at.is_some_and(|at| at < waist_at), "{steps:?}");
    assert_eq!(steps.last().map(|s| s.kind), Some(SewingStepKind::Buttons));
    let from_waist = |engine: &Engine| {
        let scene = &engine.scene().pattern;
        let lap = &scene.laps().laps()[0];
        let id = scene.seam_pieces().nth(lap.piece as usize).expect("one");
        let long = scene.opened(id).expect("a piece").edges[lap.edge as usize].len_mm;
        long - lap.buttons_mm[lap.buttons_mm.len() - 1]
    };
    assert!((from_waist(&engine) - 22.5).abs() < 1e-6);
    // Down to the hem the row goes on, and nothing takes it.
    buttons(&mut engine, None);
    buttons(&mut engine, Some(15));
    let laps = engine.scene().pattern.laps().laps();
    assert_eq!(laps.len(), 2);
    assert!(laps.iter().all(|l| l.caught == [None; 2]), "{laps:?}");
}

/// The hem of a bodice is above the hips: its last button is as near to it as to a seam, at every
/// size. That of a dress is left open to walk.
#[test]
fn the_last_button_is_near_a_hem_above_the_hips() {
    for size in [38, 44, 54] {
        for (name, from_hem) in [("corpetto-piega", 21.0), ("abito", 100.0)] {
            let mut engine = load(name);
            engine.submit(Command::ApplySize {
                size,
                gesture: GestureId(2),
            });
            settle(&mut engine);
            buttons(&mut engine, Some(12));
            let scene = &engine.scene().pattern;
            let lowest = scene.laps().laps().iter().find(|l| {
                let id = scene.seam_pieces().nth(l.piece as usize).expect("one");
                let outline = scene.opened(id).expect("a piece");
                let long = outline.edges[l.edge as usize].len_mm;
                let last = l.buttons_mm.last().copied().unwrap_or(f64::NAN);
                (long - last - from_hem).abs() < 1e-6
            });
            assert!(lowest.is_some(), "{name} {size}: {:?}", scene.laps().laps());
        }
    }
}

/// Every way to cut the centre of a bodice and of its skirt: a row of buttons is caught in the waist
/// only where the garment does not open from the neckline to the hem, and one that holds with no
/// end caught opens it so.
#[test]
fn a_row_is_caught_only_where_the_garment_does_not_open_there() {
    use mou_core::scene::entry::{OpenSide, Way};
    let kinds = [
        CentreKind::Fold,
        CentreKind::Seam,
        CentreKind::Open,
        CentreKind::Buttons { mm: 12 },
        CentreKind::Buttons { mm: 15 },
    ];
    let open = |kind: CentreKind| matches!(kind, CentreKind::Open | CentreKind::Buttons { .. });
    let mut engine = load("abito");
    for bodice in kinds {
        for skirt in kinds {
            for (piece, kind) in [(0, bodice), (2, skirt)] {
                let edge = EdgeKey {
                    piece: PieceId(piece),
                    curve: FRONT,
                };
                engine.submit(Command::Edit {
                    edit: Edit::SetEdgeCentre {
                        edge,
                        kind: Some(kind),
                    },
                    gesture: None,
                });
            }
            settle(&mut engine);
            let what = format!("{bodice:?} over {skirt:?}");
            let scene = &engine.scene().pattern;
            let entry = scene.entry().expect("an entry");
            let undone = entry.way == Some(Way::Undone(OpenSide::Front));
            assert_eq!(undone, open(bodice) && open(skirt), "{what}: {entry:?}");
            let laps = scene.laps().laps();
            let buttoned = [bodice, skirt].map(|k| k.button_mm().is_some());
            let count = buttoned.iter().filter(|b| **b).count();
            assert_eq!(laps.len(), count, "{what}");
            for lap in laps {
                let caught = lap.caught.iter().flatten().count();
                if undone && bodice != skirt {
                    assert_eq!(lap.problem, Some(LapProblem::Beyond), "{what}");
                } else {
                    assert_eq!(lap.problem, None, "{what}");
                    assert_eq!(caught, usize::from(!undone), "{what}");
                }
            }
            let steps = &view(&engine).sewing;
            let lapped = steps.iter().any(|s| s.kind == SewingStepKind::Lap);
            assert_eq!(lapped, laps.iter().any(|l| l.problem.is_none()), "{what}");
        }
    }
}
