//! What the print says in English of the facings, of the buttons and of the pockets (M9, T5), whole
//! sentences as they are read on the cover, on a skirt and on a blouse made by hand of straight
//! pieces. Their shapes are tested in Italian in `facing_pdf.rs`, `lap_pdf.rs` and `pocket_pdf.rs`.
//!
//! With `MOU_FACING_EN_OUT` the prints are written there, to be looked at.

use glam::DVec2;
use mou_io::lang::Lang;
use mou_io::pdf::{
    Bands, EdgingKind, Facing, FacingEndNote, FacingPartNote, FacingRefusal, Facings, Flies,
    Flounces, LapNote, LapRefusal, Laps, NestedSizes, PocketNote, PocketRefusal, Pockets,
    PrintMeta, Zip, ZipEdge, ZipPlace, Zips, write_nested_pdf, write_pdf,
};
use mou_pattern::allowance::CutLine;
use mou_pattern::outline::{CentreKind, PatternEdge, PatternPiece};
use mou_pattern::piece::RimKind;
use mou_pattern::seams::{Seam, SeamKind, SeamRun, SeamSide, SeamTable};
use mou_pattern::sheet::{
    CentreSide, Layer, Paper, PrintCentre, PrintPiece, Sheet, SheetWorkspace, layout,
};

static NO_ZIPS: Zips = Zips::NONE;
static NO_BANDS: Bands = Bands::NONE;
static NO_FLIES: Flies = Flies::NONE;
static NO_FLOUNCES: Flounces = Flounces::NONE;
static NO_COLLARS: mou_io::pdf::Collars = mou_io::pdf::Collars::NONE;

/// The overlap of the blouse, mm.
const LAP: f64 = 15.0;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

struct Item {
    name: &'static str,
    pair: bool,
    piece: PatternPiece,
    cut: CutLine,
    centres: [Option<PrintCentre>; 4],
}

/// A rectangle: edge 0 on its left from the top down, 1 below, 2 on its right, 3 above. On the
/// fold along edge 0 if `fold`, otherwise with a margin of 10 mm all round, and `more` on the left.
fn item(name: &'static str, [wide, high]: [f64; 2], fold: bool, more: f64) -> Item {
    let points = vec![
        DVec2::ZERO,
        v(0.0, high),
        v(wide, high),
        v(wide, 0.0),
        DVec2::ZERO,
    ];
    let edge = |k: u32| PatternEdge {
        arc: k,
        curve: k,
        kind: RimKind::Free,
        line: k..k + 2,
        len_mm: if k.is_multiple_of(2) { high } else { wide },
    };
    let middle = v(wide, high) / 2.0;
    let up = v(0.0, (high * 0.3).min(60.0));
    let piece = PatternPiece {
        edges: (0..4).map(edge).collect(),
        rim_at: (0..5).collect(),
        bbox: [DVec2::ZERO, v(wide, high)],
        grain: [middle + up, middle - up],
        label_at: middle,
        label_room_mm: wide.min(high) / 2.0,
        points,
        ..PatternPiece::default()
    };
    let left = if fold { 0.0 } else { -10.0 - more };
    let (lo, hi) = (v(left, -10.0), v(wide + 10.0, high + 10.0));
    let cut = CutLine {
        points: vec![lo, v(lo.x, hi.y), hi, v(hi.x, lo.y), lo],
        bbox: [lo, hi],
        grain: piece.grain,
        darts: Vec::new(),
        fold: fold.then_some([lo, v(lo.x, hi.y)]),
    };
    Item {
        name,
        pair: !fold,
        piece,
        cut,
        centres: [None; 4],
    }
}

fn centre(mut of: Item, kind: CentreKind, side: CentreSide) -> Item {
    of.centres[0] = Some(PrintCentre { kind, side });
    of
}

/// The seams of a garment, each between two edges of its pieces.
fn seams(all: &[[(u32, u32); 2]]) -> SeamTable {
    let mut out = SeamTable::default();
    for (k, sides) in (0..).zip(all) {
        let twin = sides[0] == sides[1];
        out.seams.push(Seam {
            arc: k,
            curve: k,
            kind: SeamKind::Join,
            sides: [0, 1].map(|n| SeamSide {
                piece: sides[n].0,
                edge: sides[n].1,
                reversed: false,
                twin: twin && n == 1,
            }),
            label: k,
            len_mm: [600.0; 2],
            fullness: [1.0; 2],
            run: k,
        });
        out.runs.push(SeamRun {
            curve: k,
            seams: k..k + 1,
            len_mm: [600.0; 2],
            sewn_mm: [600.0; 2],
        });
    }
    out
}

struct Garment {
    items: Vec<Item>,
    seams: SeamTable,
    facings: Facings,
    laps: Laps,
    pockets: Pockets,
    zips: Zips,
}

fn facing(at: EdgingKind, label: u32, parts: [FacingPartNote; 2]) -> Facing {
    Facing {
        id: label,
        label,
        at: Some(at),
        width_mm: 45.0,
        ring_mm: 921.0,
        parts: parts.into(),
        sewn_edges: vec![(0, 3), (1, 3)],
        refused: None,
    }
}

fn pocket(label: u32, right_only: bool) -> PocketNote {
    PocketNote {
        id: 4,
        label,
        seam: 0,
        below: None,
        both: !right_only,
        right_only,
        open_mm: [20.0, 170.0],
        sewn: vec![(0, 2, [340.0, 530.0]), (1, 2, [340.0, 530.0])],
        margin_mm: 15.0,
        refused: None,
    }
}

/// A skirt with a front on the fold, a pocket in each side, and a facing at the waist; `wide`:
/// half of its front.
fn skirt(wide: f64) -> Garment {
    let ends = |far| FacingPartNote {
        ends: [FacingEndNote::Sewn, far],
        darts_mm: vec![70.0],
    };
    let fold = centre(
        item("Front", [wide, 600.0], true, 0.0),
        CentreKind::Fold,
        CentreSide::Front,
    );
    let back = centre(
        item("Back", [wide, 600.0], false, 0.0),
        CentreKind::Seam,
        CentreSide::Back,
    );
    Garment {
        items: vec![
            fold,
            back,
            item("Waist facing \u{2013} Front", [45.0, wide], false, 0.0),
            item("Waist facing \u{2013} Back", [45.0, wide], false, 0.0),
            item("Left pocket bag", [150.0, 190.0], false, 0.0),
            item("Right pocket bag", [150.0, 190.0], false, 0.0),
        ],
        seams: seams(&[[(0, 2), (1, 2)], [(1, 0), (1, 0)]]),
        facings: Facings {
            facings: vec![facing(
                EdgingKind::Waist,
                2,
                [ends(FacingEndNote::Fold), ends(FacingEndNote::Sewn)],
            )],
        },
        laps: Laps::NONE,
        pockets: Pockets {
            pockets: vec![pocket(3, false)],
        },
        zips: Zips::NONE,
    }
}

/// The same skirt with a zip down its left side: a pocket on the right alone.
fn zipped_skirt() -> Garment {
    let mut out = skirt(230.0);
    let left = FacingEndNote::Turned { left_only: true };
    for part in &mut out.facings.facings[0].parts {
        part.ends = [left; 2];
    }
    out.items.remove(4);
    out.pockets.pockets = vec![pocket(3, true)];
    let edge = |piece| ZipEdge {
        zip: 0,
        seam: 0,
        piece,
        edge: 2,
        open_mm: [400.0, 600.0],
        margin_mm: 10.0,
        whole: false,
    };
    out.zips = Zips {
        zips: vec![Zip {
            id: 0,
            place: ZipPlace::Left,
            cm: 20,
            short: false,
            asked_cm: None,
            upright: true,
            stops: [false, true],
        }],
        edges: vec![edge(0), edge(1)],
        ..Zips::NONE
    };
    out
}

/// A blouse with `count` buttons at the centre front, 80 mm apart, and their facing alone.
fn blouse(count: u32) -> Garment {
    let front = centre(
        item("Front", [230.0, 600.0], false, LAP),
        CentreKind::Open,
        CentreSide::Front,
    );
    let back = centre(
        item("Back", [230.0, 600.0], true, 0.0),
        CentreKind::Fold,
        CentreSide::Back,
    );
    let at = |k: u32| 16.0 + 80.0 * f64::from(k);
    let lap = LapNote {
        piece: 0,
        edge: 0,
        back: false,
        label: 1,
        lap_mm: LAP,
        button_mm: 12.0,
        lap_edge: [v(-LAP, 0.0), v(-LAP, 600.0)],
        holes: (0..count)
            .map(|k| [v(12.0, at(k)), v(-3.0, at(k))])
            .collect(),
        buttons: (0..count).map(|k| v(0.0, at(k))).collect(),
        caught: [None; 2],
        faced: [FacingEndNote::Sewn; 2],
        refused: None,
    };
    Garment {
        items: vec![
            front,
            back,
            item("Button facing \u{2013} Front", [60.0, 600.0], false, 0.0),
        ],
        seams: seams(&[[(0, 2), (1, 2)]]),
        facings: Facings::NONE,
        laps: Laps { laps: vec![lap] },
        pockets: Pockets::NONE,
        zips: Zips::NONE,
    }
}

impl Garment {
    fn pieces(&self) -> Vec<PrintPiece<'_>> {
        let items = self.items.iter();
        items
            .map(|i| PrintPiece {
                piece: &i.piece,
                cut_line: &i.cut,
                notches: &[],
                name: i.name,
                mirrored_pair: i.pair,
                centre: &i.centres,
                gather: &[],
            })
            .collect()
    }

    fn meta(&self) -> PrintMeta<'_> {
        PrintMeta {
            lang: Lang::En,
            title: "Trial",
            size_label: "Size IT 44",
            body: &[],
            hem: true,
            centres: &[],
            openings: &[],
            entry: None,
            edging: &[],
            zips: &self.zips,
            slits: &NO_ZIPS,
            bands: &NO_BANDS,
            facings: &self.facings,
            pockets: &self.pockets,
            laps: &self.laps,
            flies: &NO_FLIES,
            collars: &NO_COLLARS,
            flounces: &NO_FLOUNCES,
        }
    }

    /// The words of the cover, and those of the sheet.
    fn print(&self, file: &str) -> [String; 2] {
        let pieces = self.pieces();
        let mut sheet = Sheet::new();
        layout(&pieces, Paper::A0, &mut SheetWorkspace::new(), &mut sheet).expect("a layout");
        let mut bytes = Vec::new();
        write_pdf(&pieces, &self.seams, &sheet, &self.meta(), &mut bytes).expect("a pdf");
        read(&bytes, sheet.pages.len(), file)
    }
}

/// The words of the cover, and those of the last `sheets` pages; the print goes in
/// `MOU_FACING_EN_OUT` too.
fn read(bytes: &[u8], sheets: usize, file: &str) -> [String; 2] {
    if let Some(out) = std::env::var_os("MOU_FACING_EN_OUT") {
        std::fs::create_dir_all(&out).expect("a folder");
        std::fs::write(std::path::Path::new(&out).join(file), bytes).expect("a file");
    }
    let text: String = bytes.iter().map(|&b| char::from(b)).collect();
    let pages = text.split("\nstream\n").skip(1);
    let pages: Vec<String> = pages
        .map(|page| {
            let page = page.split("\nendstream").next().unwrap_or_default();
            let lines = page.lines().filter_map(|l| {
                let of = l.strip_suffix(") Tj")?.strip_prefix('(')?;
                let of = of.replace("\\(", "(").replace("\\)", ")");
                let of = of.replace("\\223", "\u{201C}").replace("\\224", "\u{201D}");
                Some(of.replace("\\226", "\u{2013}"))
            });
            lines.collect::<Vec<_>>().join(" ")
        })
        .collect();
    let (cover, sheets) = pages.split_at(pages.len() - sheets);
    [cover.join(" "), sheets.join(" ")]
}

/// Every one of `said` is in `text`, one after the other.
fn in_order(text: &str, said: &[&str]) {
    let mut from = 0;
    for w in said {
        let at = text[from..].find(w);
        from += at.unwrap_or_else(|| panic!("{w:?} not after {:?} in {text}", &text[..from]));
    }
}

#[test]
fn a_facing_is_told_and_sewn_in_english() {
    let [cover, sheet] = skirt(230.0).print("skirt.pdf");
    in_order(
        &cover,
        &[
            "+ 2 in fusible interfacing",
            "of fusible interfacing 90 cm wide, the light kind that you stick on with an iron.",
            " Facing A facing is a strip with the same shape as the edge: you sew it to the edge and \
             turn it to the inside of the garment, so it does not show from the outside.",
            "Letter C, waist. Width of the facing: 4.5 cm. Length of the edge: 92.1 cm.",
            "Prepare the facing: press the fusible interfacing onto the wrong side of each piece, \
             with its glue side, the rough one, against the fabric.",
            "Join the pieces of each facing at the short ends marked \u{201C}join\u{201D}, right \
             sides together",
            "Press the seam allowances open. Then sew a zigzag along the edge without a letter",
            "Sew C to C. With the garment right side out, lay the facing on the edge, right sides \
             together, its seams on those of the garment, the notch marked \u{201C}dart\u{201D} on \
             the sewn dart. Pin it, and sew along the dashed line beside the letter.",
            "Trim the seam allowances you have just sewn to 5 mm.",
            "Understitch: open the facing outwards",
            "Turn the facing to the inside of the garment and press the edge.",
            "Waist facing with Front and Back: 921.0 mm",
        ],
    );
    for said in ["join (seam A)", "dart", "+ 2 in fusible interfacing"] {
        assert!(sheet.contains(said), "{said:?} not in {sheet}");
    }
}

#[test]
fn a_pocket_is_told_and_sewn_in_english() {
    let [cover, sheet] = skirt(230.0).print("skirt.pdf");
    in_order(
        &cover,
        &[
            " Pockets Letter D, in seam A (Front with Back), on both sides. The opening for the hand \
             is 15 cm long. The seam allowance there is 15 mm, already included in the cutting line.",
            "1. Prepare pocket D before you close the side. You make it in the same way on both \
             sides. Each pocket has two bags, one for Front and one for Back. Lay the bag on its \
             piece, right sides together, edge D on edge D, with the two notches of the bag level \
             with the two double circles. The bag must hang down towards the hem",
            "sew 1 cm from the cut edge, along the whole edge of the bag. Do not sew on the dashed \
             line, which is that of the side seam: this seam is 5 mm nearer the edge, so it stays \
             hidden.",
            "2. Open each bag outwards",
            "3. ",
            " Keep the two bags open outwards, one on top of the other, and sew only the side of the \
             garment. From the top, stop at the first double circle",
            "4. Close the pocket: sew the two bags together",
            "5. Turn the bag towards the front.",
            "Pocket bags with Front and Back: 190.0 mm",
        ],
    );
    assert_eq!(sheet.matches("sew 1 cm from the edge").count(), 2);
}

#[test]
fn a_zip_on_the_left_is_told_at_both_sides() {
    let [cover, sheet] = zipped_skirt().print("skirt_zip.pdf");
    in_order(
        &cover,
        &[
            "on the right only: on the left there is the zip.",
            "You make it only on the wearer's right.",
            "on the right all but the pocket",
            "On the right, keep the two bags open outwards",
            "Where it says \u{201C}fold back\u{201D}, do not join: fold 1.5 cm from the cut edge to \
             the wrong side, along the dashed line, and press. Where it says what to do on the left \
             and on the right, it means the left and the right of the person wearing the garment",
            "Open the zip first. The facing ends 5 mm before its teeth",
            "sew the end of the facing to the zip tape by hand, away from the teeth.",
        ],
    );
    let both = "on the left fold back 1.5 cm, on the right join (seam A)";
    assert!(sheet.contains(both), "{both:?} not in {sheet}");
}

#[test]
fn the_buttons_are_told_and_sewn_in_english() {
    let [cover, sheet] = blouse(7).print("blouse.pdf");
    in_order(
        &cover,
        &[
            " Buttons The garment closes at the centre front with buttons. Each half goes 1.5 cm past \
             the centre line: this is the overlap",
            "You need 7 buttons, 12 mm across.",
            "Measure from the finished edge at the top, along the centre line, on the sewn garment. \
             The first button is at 1.6 cm. Below it there is one every 8 cm.",
            "The buttonholes go on the wearer's right, the buttons on the wearer's left.",
            "Letter B: the button facing.",
            "Sew B to B (button edge). With the garment",
            "At the top, sew the button facing to the edge of the garment too, where the \
             pattern says \u{201C}sew to the edge of the garment\u{201D}.",
            "sew it to the garment along the hem line",
            "Make the buttonholes on the wearer's right, as on the pattern: horizontal, 15 mm long.",
            "Sew the buttons on the wearer's left. Close the garment with the centre front line of \
             one side on that of the other",
            "Button facing with Front: 600.0 mm",
        ],
    );
    for said in [
        "overlap 1.5 cm",
        "buttonholes on the wearer's right, buttons on the left",
        "sew to the edge of the garment",
        "sew along the hem line",
    ] {
        assert!(sheet.contains(said), "{said:?} not in {sheet}");
    }
}

#[test]
fn what_is_missing_says_why() {
    let bias = "Finish that edge with a strip cut on the bias.";
    for (why, said) in [
        (FacingRefusal::NotClosed, "does not go all the way round"),
        (FacingRefusal::Sewn, "is a seam between two pieces"),
        (FacingRefusal::Taken, "already has another facing"),
        (FacingRefusal::Band, "already has the waistband"),
        (FacingRefusal::Slit, "A slit starts from that edge"),
        (FacingRefusal::Gathered, bias),
        (FacingRefusal::Narrow, bias),
        (FacingRefusal::Shape, bias),
    ] {
        let mut g = skirt(230.0);
        g.items.drain(2..4);
        let facing = &mut g.facings.facings[0];
        facing.refused = Some(why);
        facing.parts.clear();
        facing.sewn_edges.clear();
        let [cover, _] = g.print("no_facing.pdf");
        let missing = "Warning: the facing (waist) you asked for is missing.";
        in_order(&cover, &[missing, said]);
    }
    for (why, said) in [
        (PocketRefusal::Short, "no room for the pocket bag"),
        (PocketRefusal::Zip, "The zip is in that seam"),
        (PocketRefusal::Slit, "The slit is in that seam"),
        (PocketRefusal::Gathered, "That seam is gathered"),
        (PocketRefusal::Facing, "use a waistband instead"),
        (PocketRefusal::Shape, "The seam curves too much there"),
    ] {
        let mut g = skirt(230.0);
        g.items.truncate(4);
        g.pockets.pockets[0].refused = Some(why);
        let [cover, _] = g.print("no_pocket.pdf");
        in_order(
            &cover,
            &["Warning: the pocket you asked for is missing.", said],
        );
    }
    for (why, said) in [
        (LapRefusal::Short, "too short there for two buttons"),
        (LapRefusal::Bent, "The centre is not straight there"),
        (LapRefusal::Shape, "no room for the overlap"),
        (LapRefusal::Closure, "already has a zip or a slit"),
        (LapRefusal::Beyond, "Beyond the seam where they end"),
    ] {
        let mut g = blouse(7);
        g.items.truncate(2);
        g.laps.laps[0].refused = Some(why);
        let [cover, _] = g.print("no_buttons.pdf");
        let missing = "Warning: the buttons you asked for at the centre front are missing.";
        in_order(&cover, &[missing, said]);
    }
}

/// Two sizes of a garment in one print, 46 and 44.
fn nested(all: &[Garment; 2], file: &str) -> String {
    let pieces: Vec<Vec<PrintPiece<'_>>> = all.iter().map(Garment::pieces).collect();
    let layers: Vec<Layer<'_>> = pieces
        .iter()
        .map(|p| Layer {
            pieces: p,
            shift: &[],
        })
        .collect();
    let mut sheet = Sheet::new();
    let mut ws = SheetWorkspace::new();
    layout(&pieces[0], Paper::A0, &mut ws, &mut sheet).expect("a layout");
    let sizes = NestedSizes {
        sizes: &[46, 44],
        hems: &[true; 2],
        openings: &[&[][..]; 2],
        zips: &[&all[0].zips, &all[1].zips],
        slits: &[&NO_ZIPS; 2],
        entries: &[None; 2],
        edging: &[&[][..]; 2],
        bands: &[&NO_BANDS; 2],
        facings: &[&all[0].facings, &all[1].facings],
        pockets: &[&all[0].pockets, &all[1].pockets],
        laps: &[&all[0].laps, &all[1].laps],
        flies: &[&NO_FLIES; 2],
        collars: &[&NO_COLLARS; 2],
        flounces: &[&NO_FLOUNCES; 2],
    };
    let mut bytes = Vec::new();
    let meta = all[0].meta();
    write_nested_pdf(&layers, &sizes, &all[0].seams, &sheet, &meta, &mut bytes).expect("a pdf");
    let [cover, _] = read(&bytes, sheet.pages.len(), file);
    cover
}

#[test]
fn every_size_says_its_own() {
    let cover = nested(&[blouse(7), blouse(6)], "blouse_sizes.pdf");
    in_order(
        &cover,
        &[
            "Size IT 44: you need 6 buttons, 12 mm across. Size IT 46: you need 7 buttons",
            "The buttonholes and the buttons are drawn for size IT 46. In the other sizes, mark them \
             with the measurements given above, along the centre line. In every size the centre line \
             is 2.5 cm from the cut edge of the overlap.",
            "at the heights for your size",
        ],
    );
    let mut small = skirt(210.0);
    small.facings.facings[0].parts[0].darts_mm.clear();
    small.facings.facings[0].parts[1].darts_mm.clear();
    let cover = nested(&[skirt(230.0), small], "skirt_sizes.pdf");
    in_order(
        &cover,
        &[
            "the two double circles for your size.",
            "the notch marked \u{201C}dart\u{201D}, if your size has it, on the sewn dart",
        ],
    );
    let mut small = blouse(7);
    small.laps.laps[0].refused = Some(LapRefusal::Short);
    let cover = nested(&[blouse(7), small], "blouse_one_size.pdf");
    let missing = "Warning: in size IT 44 the buttons you asked for at the centre front";
    assert!(cover.contains(missing), "{cover}");
}
