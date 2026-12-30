//! The rules of "can it be put on?" (M8-T04, `mou_core::scene::entry`): cuffs and ankles without
//! an opening, a skirt with both centres on the fold, a zip down the side of the one-shoulder
//! dress, a knit, what is not known; and that opening more, or a wider garment, never turns a
//! "yes" into a "no". The verdicts of the reference garments are in `entry_golden.rs`.

#[allow(dead_code)]
#[path = "common/entry_garment.rs"]
mod entry_garment;
#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use std::path::Path;

use entry_garment::EntryGarment;
use mou_core::scene::entry::{
    EntryOpenings, OpenSide, OpenSpan, Place, RemedyPart, Silence, Verdict, Way,
};
use mou_core::{
    CentreKind, Closure, ClosureFrom, ClosureKind, Command, CurveId, EdgeKey, Edit, Engine,
    FabricPreset, PieceId, RefLineKey,
};
use mou_mesh::body::passage::{ADULT_FOOT_MM, ADULT_HAND_MM};
use mou_pattern::outline::PatternPiece;
use mou_pattern::seams::SeamKind;
use mou_pattern::sheet::CentreSide;
use proptest::prelude::*;
use sim_garment::garment;

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

fn load(name: &str, size: u32) -> Engine {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    garment(&std::fs::read_to_string(path).expect("a garment"), size)
}

fn edit(engine: &mut Engine, edit: Edit) {
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn worn(engine: &Engine) -> mou_core::scene::entry::Entry {
    let read = EntryGarment::of(engine);
    read.check(&read.worn(engine))
}

/// The hem of the long sleeve as it is traced, not opened: with 10 mm of ease the hand just
/// passes, 186 mm for 187; without ease it does not.
#[test]
fn a_cuff_as_it_is_traced() {
    for size in SIZES {
        let mut engine = load("corpetto-manica-lunga", size);
        for piece in [2, 3] {
            let edge = EdgeKey {
                piece: PieceId(piece),
                curve: CurveId(11),
            };
            edit(&mut engine, Edit::SetEdgeSpread { edge, ratio: None });
        }
        let found = worn(&engine);
        assert_eq!(found.verdict, Verdict::Just, "{size}: {found:?}");
        assert_eq!(
            (found.at, found.need_mm),
            (Some(Place::Sleeve), ADULT_HAND_MM)
        );
        assert!((found.have_mm - 186.0).abs() < 2.0, "{size}: {found:?}");

        edit(&mut engine, Edit::SetEase { mm: 0.0 });
        let found = worn(&engine);
        assert_eq!(found.verdict, Verdict::No, "{size}: {found:?}");
        assert_eq!(
            (found.at, found.need_mm),
            (Some(Place::Sleeve), ADULT_HAND_MM)
        );
        assert!(found.have_mm < 170.0, "{size}: {found:?}");
    }
}

/// Trousers down to the ankle: without ease the foot does not pass.
#[test]
fn an_ankle_without_ease() {
    for size in SIZES {
        let mut engine = load("pantaloni", size);
        edit(&mut engine, Edit::SetEase { mm: 0.0 });
        let found = worn(&engine);
        assert_eq!(found.verdict, Verdict::No, "{size}: {found:?}");
        assert_eq!(found.way, Some(Way::Feet));
        assert_eq!((found.at, found.need_mm), (Some(Place::Leg), ADULT_FOOT_MM));
        assert!(found.have_mm < 290.0, "{size}: {found:?}");
    }
}

/// The guided skirt with the back on the fold has no centre to open: "no", and the side is the
/// seam to open. Opened as proposed, it goes in.
#[test]
fn a_skirt_with_both_centres_on_the_fold() {
    for size in SIZES {
        let mut engine = load("gonna-guidata", size);
        let pieces: Vec<PieceId> = engine.scene().pattern.seam_pieces().collect();
        for piece in pieces {
            let edge = EdgeKey {
                piece,
                curve: CurveId::CENTRE_BACK,
            };
            let kind = Some(CentreKind::Fold);
            edit(&mut engine, Edit::SetEdgeCentre { edge, kind });
        }
        let found = worn(&engine);
        assert_eq!(found.verdict, Verdict::No, "{size}: {found:?}");
        assert_eq!((found.way, found.at), (Some(Way::Feet), Some(Place::Waist)));
        let remedy = found.remedy.expect("a side to open");
        assert_eq!(remedy.side, OpenSide::Left, "{size}: {remedy:?}");
        assert!((100.0..260.0).contains(&remedy.mm), "{size}: {remedy:?}");
        put(&mut engine, &remedy.parts);
        let found = worn(&engine);
        assert_eq!(found.verdict, Verdict::Yes, "{size}: {remedy:?} {found:?}");
    }
}

/// Puts the zips a remedy proposes in the document.
fn put(engine: &mut Engine, parts: &[Option<RemedyPart>]) {
    for part in parts.iter().flatten() {
        let closure = Closure {
            from: part.from,
            mm: part.mm,
            kind: ClosureKind::Zip,
        };
        edit(
            engine,
            Edit::SetClosure {
                curve: part.curve,
                closure: Some(closure),
            },
        );
    }
}

/// The dress on one shoulder: "no" until its side opens, never for the border over the head and
/// one shoulder.
#[test]
fn a_zip_down_the_side_of_the_one_shoulder_dress() {
    for size in SIZES {
        let mut engine = load("abito-monospalla", size);
        let found = worn(&engine);
        assert_eq!(found.verdict, Verdict::No, "{size}");
        let remedy = found.remedy.expect("a side to open");
        assert_eq!(remedy.side, OpenSide::Line, "{size}: {remedy:?}");
        put(&mut engine, &remedy.parts);
        let found = worn(&engine);
        assert!(
            matches!(found.verdict, Verdict::Yes | Verdict::Just),
            "{size}: {remedy:?} {found:?}"
        );
        assert!(found.one_shoulder);
        // A short one at the armhole does not reach the waist.
        let mut engine = load("abito-monospalla", size);
        let short = RemedyPart {
            curve: CurveId(2),
            from: ClosureFrom::Start,
            mm: Some(60.0),
        };
        put(&mut engine, &[Some(short)]);
        assert_eq!(worn(&engine).verdict, Verdict::No, "{size}");
    }
}

/// The bodice `corpetto-piega` at size 44, closed behind, `times` as wide and pulled down from
/// the bust to the calves: narrowest just above a hem twice as wide, below the crotch. With
/// `open_mm` open down the back from the neckline.
///
/// By hand and not by tracing: a line on the body below the crotch goes round one leg, so what
/// is traced down there has legs.
fn mermaid(times: f64, open_mm: f64) -> (EntryGarment, EntryOpenings) {
    const HEM_Y: f64 = 300.0;
    let engine = load("corpetto-piega", 44);
    let line = |key| f64::from(engine.scene().body.ref_line(key).points[0].y);
    let (bust, waist) = (line(RefLineKey::Bust), line(RefLineKey::Waist));
    let mut read = EntryGarment::of(&engine);
    let mut openings = EntryOpenings::default();
    for (p, part) in (0..).zip(&mut read.parts) {
        let rim_y = |part: &entry_garment::EntryPart, k: u32| {
            let rim = &part.mesh.rim;
            part.pos[rim[k as usize % rim.len()] as usize].y
        };
        let mut hems = Vec::new();
        for (e, arc) in part.mesh.rim_arcs.iter().enumerate() {
            let (a, b) = (rim_y(part, arc.rim.start), rim_y(part, arc.rim.end));
            if part.centre[e].is_none() && f64::midpoint(a, b) < waist + 30.0 {
                hems.push(e);
            }
            // The upper end of the centre back.
            let back = part.centre[e].is_some_and(|c| c.side == CentreSide::Back);
            if back && open_mm > 0.0 {
                let len = part.opened.edges[e].len_mm * times;
                let mm = if a > b {
                    [0.0, open_mm]
                } else {
                    [len - open_mm, len]
                };
                let edge = u32::try_from(e).expect("an edge");
                openings.push(OpenSide::Back, [OpenSpan { piece: p, edge, mm }]);
            }
        }
        assert_ne!(hems.len(), 0, "a hem");
        for q in &mut part.pos {
            if q.y < bust {
                q.y = bust - (bust - q.y) * (bust - HEM_Y) / (bust - waist);
            }
        }
        for uv in &mut part.uv {
            *uv *= times;
        }
        for of in [&mut part.outline, &mut part.hemmed, &mut part.opened] {
            for point in &mut of.points {
                *point *= times;
            }
            for (e, edge) in of.edges.iter_mut().enumerate() {
                edge.len_mm *= if hems.contains(&e) {
                    2.0 * times
                } else {
                    times
                };
            }
        }
    }
    read.find_rings();
    (read, openings)
}

/// The zip of `mm` from the start of `curve`, and a waistband of 40 mm if `band`.
fn zipped(name: &str, size: u32, zips: &[(CurveId, f64)], band: bool) -> Engine {
    let mut engine = load(name, size);
    for &(curve, mm) in zips {
        let part = RemedyPart {
            curve,
            from: ClosureFrom::Start,
            mm: Some(mm),
        };
        put(&mut engine, &[Some(part)]);
    }
    if band {
        let curve = CurveId(0);
        let mm = Some(40.0);
        edit(&mut engine, Edit::SetBand { curve, mm });
        let bands = engine.scene().pattern.bands().bands();
        assert!(bands.len() == 1 && bands[0].problem.is_none(), "{name}");
    }
    engine
}

/// The waist of 720.7 mm with 80 mm open at the side and 80 behind is 1041 for hips of 980. A
/// waistband opens in one place only and is sewn over the other: 881.
#[test]
fn a_waistband_opens_in_one_place() {
    let side = {
        let engine = load("gonna-ruota", 44);
        let seams = &engine.scene().pattern.seams().seams;
        let side = seams.iter().find(|s| !s.sides[1].twin);
        CurveId(side.expect("a side").curve)
    };
    let (side, back) = ((side, 80.0), (CurveId::CENTRE_BACK, 80.0));
    assert_eq!(
        worn(&zipped("gonna-ruota", 44, &[side, back], false)).verdict,
        Verdict::Yes
    );
    for zips in [&[side][..], &[back], &[side, back]] {
        let engine = zipped("gonna-ruota", 44, zips, true);
        let found = worn(&engine);
        assert_eq!(found.verdict, Verdict::No, "{zips:?}: {found:?}");
        assert_eq!((found.way, found.at), (Some(Way::Feet), Some(Place::Waist)));
        assert!((found.need_mm - 980.0).abs() < 1.0, "{found:?}");
        assert!((found.have_mm - 880.7).abs() < 3.0, "{zips:?}: {found:?}");
    }
    // One is enough if it is long enough and the band starts there.
    let long = zipped("gonna-ruota", 44, &[(side.0, 200.0), back], true);
    assert_eq!(worn(&long).verdict, Verdict::Yes);
}

/// By hand: over the shoulders, 591.1 + 0.4616 times the bust, a garment 74 mm short or more is
/// shut, and the feet decide. The names of the numbers are theirs.
#[test]
fn the_shoulders_shut_the_way_over_the_head() {
    let back = |mm| [(CurveId::CENTRE_BACK, mm)];
    // 953 at the hips for shoulders of 1016 and hips of 980: 63 short, 27 short.
    let found = worn(&zipped("gonna-guidata", 44, &back(200.0), false));
    assert_eq!((found.verdict, found.way), (Verdict::Just, Some(Way::Head)));
    assert!(found.shoulders && (found.need_mm - 1015.8).abs() < 1.0);
    assert!((found.have_mm - 953.0).abs() < 8.0, "{found:?}");
    // 835 for 960 and 860; and the waist, 600.5 + 200, for the same.
    for (name, mm, have) in [
        ("gonna-guidata", 200.0, 835.0),
        ("gonna-ruota", 100.0, 800.5),
    ] {
        let mut engine = zipped(name, 38, &back(mm), false);
        let found = worn(&engine);
        assert_eq!((found.verdict, found.way), (Verdict::No, Some(Way::Feet)));
        assert!(!found.shoulders && (found.need_mm - 860.0).abs() < 1.0);
        assert!((found.have_mm - have).abs() < 8.0, "{name}: {found:?}");
        put(&mut engine, &found.remedy.expect("a longer zip").parts);
        let found = worn(&engine);
        assert_ne!(found.verdict, Verdict::No, "{name}: {found:?}");
    }
}

/// Narrow at the knee and wide at the hem: the head goes through the neckline, but the hips do
/// not come out below. Open down to the hips it goes in by the feet; wider at the knee, over the
/// head.
#[test]
fn a_mermaid_dress_has_no_legs() {
    let (read, openings) = mermaid(1.3, 100.0);
    let found = read.check(&openings);
    assert_eq!(found.verdict, Verdict::No, "{found:?}");
    assert_eq!((found.way, found.at), (Some(Way::Head), Some(Place::Hem)));
    // The whole ring, 1.3 times the waist of 721 mm, and not half of it; the hips are 980.
    assert!((930.0..960.0).contains(&found.have_mm), "{found:?}");
    assert!((found.need_mm - 980.0).abs() < 1.0, "{found:?}");
    let y = found.section_y.expect("a section");
    assert!((300.0..400.0).contains(&y), "{found:?}");

    let (read, openings) = mermaid(1.3, 300.0);
    let found = read.check(&openings);
    assert_eq!((found.verdict, found.way), (Verdict::Yes, Some(Way::Feet)));

    let (read, openings) = mermaid(1.6, 100.0);
    let found = read.check(&openings);
    assert_eq!((found.verdict, found.way), (Verdict::Yes, Some(Way::Head)));
}

/// The shoulders over the head: up to 74 mm short they are just enough, and then the feet are
/// named if they do as well.
#[test]
fn the_shoulders_go_in_with_some_trouble() {
    // 1.3 times the waist at the knee, 937: with hips and bust that pass, the shoulders are 1016
    // in the size and here as much more than the dress as they may be, or a little over that.
    let (mut read, openings) = mermaid(1.3, 100.0);
    read.body.girths.hips.body_mm = 900.0;
    read.body.girths.shoulders.adult_mm = None;
    for (more, verdict) in [
        (0.0, Verdict::Just),
        (70.0, Verdict::Just),
        (90.0, Verdict::No),
    ] {
        read.body.girths.shoulders.body_mm = 937.0 + more;
        let found = read.check(&openings);
        assert_eq!((found.verdict, found.way), (verdict, Some(Way::Head)));
        assert!(found.shoulders || more == 0.0, "{found:?}");
    }
    // The skirts open to the hips, without ease: by the feet, as one puts on a skirt.
    for name in ["gonna-guidata", "gonna-piega"] {
        for size in SIZES {
            let found = worn(&load(name, size));
            assert_eq!(found.verdict, Verdict::Just, "{name} {size}: {found:?}");
            assert_eq!((found.way, found.at), (Some(Way::Feet), Some(Place::Hips)));
        }
    }
}

/// What the check proposes for each garment, shut, is enough, and 10 mm less is not.
#[test]
fn the_remedy_is_enough_and_not_more() {
    for name in ["abito", "abito-lungo", "gonna-ruota", "pantaloni", "tuta"] {
        for size in [38, 46, 54] {
            let mut engine = load(name, size);
            let read = EntryGarment::of(&engine);
            let found = read.check(&EntryOpenings::default());
            let remedy = found.remedy.expect("a centre to open");
            assert_eq!(remedy.side, OpenSide::Back, "{name} {size}");
            assert!(remedy.mm % 10.0 == 0.0, "{name} {size}: {remedy:?}");
            put(&mut engine, &remedy.parts);
            assert_eq!(worn(&engine).verdict, Verdict::Yes, "{name} {size}");
            let mut less = remedy.parts;
            let part = less[0].as_mut().expect("a line");
            part.mm = part.mm.map(|mm| mm - 10.0);
            put(&mut engine, &less);
            assert_ne!(worn(&engine).verdict, Verdict::Yes, "{name} {size}");
        }
    }
}

/// A knit never gets a "no".
#[test]
fn a_knit_depends_on_its_stretch() {
    let mut engine = load("abito-monospalla", 44);
    let fabric = FabricPreset::Jersey;
    edit(&mut engine, Edit::SetFabric { fabric });
    let found = worn(&engine);
    assert_eq!(found.verdict, Verdict::Stretch);
    assert_eq!((found.way, found.at), (Some(Way::Head), Some(Place::Waist)));
    assert_eq!(found.remedy, None);
    let mut engine = load("gonna-ruota", 44);
    edit(&mut engine, Edit::SetFabric { fabric });
    assert_eq!(worn(&engine).verdict, Verdict::Yes);
}

/// In doubt nothing is said.
#[test]
fn what_is_not_known_is_not_said() {
    let engine = load("abito", 44);
    let silence = |change: fn(&mut EntryGarment)| {
        let mut read = EntryGarment::of(&engine);
        change(&mut read);
        read.find_rings();
        let found = read.check(&EntryOpenings::default());
        assert_eq!(found.verdict, Verdict::Unknown, "{found:?}");
        assert_eq!((found.way, found.at, found.remedy), (None, None, None));
        found.silence.expect("a reason")
    };
    assert_eq!(silence(|g| g.parts.clear()), Silence::NoPieces);
    // A piece without an outline yet, one without a flattening, a girth that is not a number.
    assert_eq!(
        silence(|g| g.parts[0].opened = PatternPiece::default()),
        Silence::NotReady
    );
    assert_eq!(silence(|g| g.parts[1].uv.clear()), Silence::NotReady);
    assert_eq!(
        silence(|g| g.body.girths.hips.body_mm = f64::NAN),
        Silence::NotReady
    );
    // The centre not sewn to its copy: the borders do not close.
    assert_eq!(silence(|g| g.seams.clear()), Silence::OpenBorder);
    // Nor is anything of the dress on one shoulder: a garment for each piece.
    let mut read = EntryGarment::of(&load("abito-monospalla", 44));
    read.seams.clear();
    read.find_rings();
    let found = read.check(&EntryOpenings::default());
    assert_eq!(found.silence, Some(Silence::Shape));
    // A waist opened all round.
    let mut engine = load("abito-monospalla", 44);
    let all = RemedyPart {
        curve: CurveId(4),
        from: ClosureFrom::Start,
        mm: None,
    };
    put(&mut engine, &[Some(all)]);
    assert_eq!(worn(&engine).silence, Some(Silence::Shape));
}

/// The better, the greater.
fn rank(verdict: Verdict) -> u8 {
    match verdict {
        Verdict::Yes => 4,
        Verdict::Just => 3,
        Verdict::Stretch => 2,
        Verdict::Unknown => 1,
        Verdict::No => 0,
    }
}

const PROPERTY: [&str; 6] = [
    "abito",
    "abito-lungo",
    "abito-monospalla",
    "gonna-guidata",
    "pantaloni",
    "tuta",
];

thread_local! {
    static READ: Vec<EntryGarment> = PROPERTY
        .iter()
        .flat_map(|name| [38, 48].map(|size| EntryGarment::of(&load(name, size))))
        .collect();
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// An opening that holds another one, on any seam.
    #[test]
    fn opening_more_never_shuts(
        which in 0..2 * PROPERTY.len(),
        seam in any::<prop::sample::Index>(),
        mut at in prop::array::uniform4(0.0..=1.0_f64),
        snap in 0..4_u8,
    ) {
        READ.with(|read| {
            let garment = &read[which];
            let joins: Vec<_> = garment
                .seams
                .seams
                .iter()
                .filter(|s| s.kind == SeamKind::Join)
                .collect();
            let side = joins[seam.index(joins.len())].sides[0];
            let len = garment.parts[side.piece as usize].opened.edges[side.edge as usize].len_mm;
            at.sort_by(f64::total_cmp);
            if snap & 1 > 0 {
                at[0] = 0.0;
            }
            if snap & 2 > 0 {
                at[3] = 1.0;
            }
            let verdict = |from: f64, to: f64| {
                let mut openings = EntryOpenings::default();
                openings.push(OpenSide::Line, [OpenSpan {
                    piece: side.piece,
                    edge: side.edge,
                    mm: [from * len, to * len],
                }]);
                garment.check(&openings)
            };
            let none = garment.check(&EntryOpenings::default());
            let (less, more) = (verdict(at[1], at[2]), verdict(at[0], at[3]));
            prop_assert!(rank(none.verdict) <= rank(less.verdict), "{none:?} {less:?}");
            prop_assert!(rank(less.verdict) <= rank(more.verdict), "{less:?} {more:?}");
            Ok(())
        })?;
    }

    /// A piece as wide or wider everywhere, with its borders.
    #[test]
    fn a_wider_garment_never_shuts(
        which in 0..2 * PROPERTY.len(),
        piece in any::<prop::sample::Index>(),
        times in 1.0..2.0_f64,
        more in 1.0..1.5_f64,
    ) {
        READ.with(|read| {
            let garment = &read[which];
            let mut last = garment.check(&EntryOpenings::default());
            for times in [times, times * more] {
                let mut wider = garment.clone();
                let k = piece.index(wider.parts.len());
                let part = &mut wider.parts[k];
                for uv in &mut part.uv {
                    *uv *= times;
                }
                for of in [&mut part.outline, &mut part.hemmed, &mut part.opened] {
                    for (e, edge) in of.edges.iter_mut().enumerate() {
                        if garment.seams.seam_of(k, e).is_none() {
                            edge.len_mm *= times;
                        }
                    }
                }
                wider.find_rings();
                let found = wider.check(&EntryOpenings::default());
                prop_assert!(rank(last.verdict) <= rank(found.verdict), "{last:?} {found:?}");
                last = found;
            }
            Ok(())
        })?;
    }
}
