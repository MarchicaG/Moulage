//! A shirt made by hand for the prints of the collar and of the cuff (M10): a front that goes on
//! beyond its centre with its facing, a back on the fold, a sleeve, then the stand, the collar and
//! the cuff as `mou_pattern` cuts them on borders as long as those of `camicetta`.
//!
//! With `MOU_COLLAR_OUT` the prints are written there, to be looked at.

#![allow(dead_code)]

use glam::DVec2;
use mou_io::lang::Lang;
use mou_io::pdf::{
    Band, BandMeets, BandNotch, BandPart, Bands, CollarNotch, CollarNote, CollarRefusal, Collars,
    CuffNote, CuffOpening, FacingEndNote, Facings, Flies, Flounces, LapNote, Laps, NestedSizes,
    OpeningMark, Pockets, PrintMeta, Zips, write_nested_pdf, write_pdf,
};
use mou_pattern::allowance::{
    AllowanceWorkspace, Allowances, CutLine, NotchMark, cut_line, notch_marks,
};
use mou_pattern::band::{BandMark, BandOrigin, BandPiece};
use mou_pattern::collar::{CollarInput, CollarPart, CollarPiece, collar};
use mou_pattern::outline::{CentreKind, PatternEdge, PatternPiece};
use mou_pattern::piece::RimKind;
use mou_pattern::rings::Place;
use mou_pattern::seams::{Notch, NotchKind, Seam, SeamKind, SeamRun, SeamSide, SeamTable};
use mou_pattern::sheet::{
    CentreSide, Layer, Paper, PrintCentre, PrintPiece, Sheet, SheetWorkspace, layout_layers,
};

/// The size and the neckline of `camicetta` there, mm: from the largest, as they are nested.
pub const SIZES: [(u32, f64); 9] = [
    (54, 431.3),
    (52, 430.5),
    (50, 429.8),
    (48, 429.0),
    (46, 427.7),
    (44, 426.2),
    (42, 424.7),
    (40, 419.8),
    (38, 411.8),
];

static NO_ZIPS: Zips = Zips::NONE;
static NO_FACINGS: Facings = Facings::NONE;
static NO_POCKETS: Pockets = Pockets::NONE;
static NO_FLIES: Flies = Flies::NONE;
static NO_FLOUNCES: Flounces = Flounces::NONE;

const MARGIN: f64 = 10.0;
const FACING_IN: f64 = 45.0;

/// The seams of the shirt, in the order of their letters.
const SHOULDER: u32 = 0;
const SLEEVE: u32 = 4;
const COLLAR: u32 = 7;
const CUFF: u32 = 5;

pub struct Item {
    /// In English, in Italian.
    name: [&'static str; 2],
    piece: PatternPiece,
    cut: CutLine,
    centre: Vec<Option<PrintCentre>>,
    marks: Vec<NotchMark>,
    pair: bool,
}

/// What a shirt is made with.
#[derive(Debug, Clone, Copy)]
pub struct Make {
    pub size: u32,
    /// 0: the collar meets flush, and there are no buttons.
    pub lap: f64,
    pub collar: bool,
    pub refused: Option<CollarRefusal>,
    pub cuff: bool,
    /// The end of the seam of the sleeve stays open.
    pub open: bool,
    /// The piece the front edge of that opening is of, of a sleeve in two.
    pub front: Option<u32>,
}

pub const SHIRT: Make = Make {
    size: 44,
    lap: 15.0,
    collar: true,
    refused: None,
    cuff: true,
    open: true,
    front: None,
};

pub struct Shirt {
    size: u32,
    items: Vec<Item>,
    pub laps: Laps,
    pub collars: Collars,
    pub bands: Bands,
    pub seams: SeamTable,
}

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn index(k: usize) -> u32 {
    u32::try_from(k).expect("a small piece")
}

fn long(points: &[DVec2]) -> f64 {
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

fn mirror(points: &[DVec2]) -> Vec<DVec2> {
    points.iter().map(|p| v(-p.x, p.y)).collect()
}

/// A quarter of an ellipse from the side to the centre, its last point too.
fn quarter(wide: f64, deep: f64) -> Vec<DVec2> {
    let at = |k: u32| f64::from(k) / 24.0 * std::f64::consts::FRAC_PI_2;
    let mut out: Vec<DVec2> = (0..24)
        .map(|k| v(wide * at(k).cos(), deep * at(k).sin()))
        .collect();
    out.push(v(0.0, deep));
    out
}

/// A piece of these edges, each with both its ends.
fn piece(edges: &[Vec<DVec2>], label_at: DVec2, room: f64) -> PatternPiece {
    let mut out = PatternPiece {
        grain: [label_at - v(0.0, 70.0), label_at + v(0.0, 70.0)],
        label_at,
        label_room_mm: room,
        ..PatternPiece::default()
    };
    for (arc, edge) in (0..).zip(edges) {
        let from = out.points.len().saturating_sub(1);
        out.points.extend(&edge[usize::from(arc > 0)..]);
        out.edges.push(PatternEdge {
            arc,
            curve: arc,
            kind: RimKind::Free,
            line: index(from)..index(out.points.len()),
            len_mm: long(edge),
        });
    }
    out.rim_at = (0..index(out.points.len())).collect();
    let first = [out.points[0]; 2];
    let wide = |b: [DVec2; 2], p: &DVec2| [b[0].min(*p), b[1].max(*p)];
    out.bbox = out.points.iter().fold(first, wide);
    out
}

/// The cutting line with the margins of the edges; those on the fold have none.
fn cut(piece: &PatternPiece, widths: &[f64], centre: &[Option<PrintCentre>]) -> CutLine {
    let kinds: Vec<Option<CentreKind>> = centre.iter().map(|c| c.map(|c| c.kind)).collect();
    let mut out = CutLine::default();
    cut_line(
        piece,
        Allowances {
            widths,
            centre_x: 0.0,
            centre: &kinds,
        },
        &mut AllowanceWorkspace::new(),
        &mut out,
    )
    .expect("a cutting line");

    out
}

/// The marks of the notches at these edges and distances.
fn marks(piece: &PatternPiece, widths: &[f64], cut: &CutLine, at: &[(u32, f64)]) -> Vec<NotchMark> {
    let notch = |&(edge, mm): &(u32, f64)| {
        let line = piece.edge_points(edge as usize);
        let mut left = mm;
        let mut found = None;
        for w in line.windows(2) {
            let len = w[0].distance(w[1]);
            let dir = (w[1] - w[0]) / len;
            if left <= len + 1e-6 {
                found = Some((w[0] + dir * left, dir));
                break;
            }
            left -= len;
        }
        let (at, dir) = found.expect("on the edge");
        let out = if piece.signed_area() < 0.0 { -1.0 } else { 1.0 };
        Notch {
            seam: 0,
            piece: 0,
            edge,
            s_mm: mm,
            from_start_mm: mm,
            at,
            dir: v(dir.y, -dir.x) * out,
            kind: NotchKind::Along,
            mate: 0,
        }
    };
    let notches: Vec<Notch> = at.iter().map(notch).collect();
    let mut out = Vec::new();
    notch_marks(piece, widths, cut, &notches, &mut out);
    out
}

fn on_centre(
    count: usize,
    edge: usize,
    kind: CentreKind,
    side: CentreSide,
) -> Vec<Option<PrintCentre>> {
    let mut out = vec![None; count];
    out[edge] = Some(PrintCentre { kind, side });
    out
}

/// How long the neckline of the front is for one of 1 mm in all, and its half width and depths.
struct Neck {
    front: Vec<DVec2>,
    back: Vec<DVec2>,
}

fn neck(ring: f64) -> Neck {
    let half = long(&quarter(75.0, 85.0)) + long(&quarter(75.0, 25.0));
    let k = ring / 2.0 / half;
    Neck {
        front: quarter(75.0 * k, 85.0 * k),
        back: mirror(&quarter(75.0 * k, 25.0 * k)),
    }
}

/// How much wider the body is at `size` than at 44, a quarter of it, mm.
fn wider(size: u32) -> f64 {
    (f64::from(size) - 44.0) * 5.0
}

const HEM: f64 = 560.0;

fn front(make: &Make, neck: &Neck) -> Item {
    let by = wider(make.size);
    let line = &neck.front;
    let (shoulder, centre) = (line[0], line[line.len() - 1]);
    let tip = v(185.0 + by * 0.4, 35.0);
    let arm = v(240.0 + by, 190.0);
    let edges = [
        line.clone(),
        vec![centre, v(0.0, HEM)],
        vec![v(0.0, HEM), v(245.0 + by, HEM)],
        vec![v(245.0 + by, HEM), arm],
        vec![arm, v(190.0 + by * 0.5, 120.0), tip],
        vec![tip, shoulder],
    ];
    let own = piece(&edges, v(130.0, 330.0), 80.0);
    let kind = if make.lap > 0.0 {
        CentreKind::Open
    } else {
        CentreKind::Seam
    };
    let centres = on_centre(6, 1, kind, CentreSide::Front);
    let mut widths = [MARGIN; 6];
    widths[2] = 20.0;
    let mut own_cut = cut(&own, &widths, &centres);
    if make.lap > 0.0 {
        // The margin of the centre is as far as the edge of the lap and its own margin.
        widths[1] = make.lap + MARGIN;
        own_cut = cut(&own, &widths, &centres);
    }
    Item {
        name: ["Front", "Davanti"],
        marks: marks(&own, &widths, &own_cut, &[(3, 150.0)]),
        cut: own_cut,
        piece: own,
        centre: centres,
        pair: true,
    }
}

fn back(make: &Make, neck: &Neck) -> Item {
    let by = wider(make.size);
    let line: Vec<DVec2> = neck.back.iter().rev().copied().collect();
    let (centre, shoulder) = (line[0], line[line.len() - 1]);
    let tip = v(-185.0 - by * 0.4, 35.0);
    let arm = v(-240.0 - by, 190.0);
    let edges = [
        line,
        vec![shoulder, tip],
        vec![tip, v(-190.0 - by * 0.5, 120.0), arm],
        vec![arm, v(-245.0 - by, HEM)],
        vec![v(-245.0 - by, HEM), v(0.0, HEM)],
        vec![v(0.0, HEM), centre],
    ];
    let own = piece(&edges, v(-130.0, 330.0), 80.0);
    let centres = on_centre(6, 5, CentreKind::Fold, CentreSide::Back);
    let mut widths = [MARGIN; 6];
    widths[5] = 0.0;
    widths[4] = 20.0;
    let own_cut = cut(&own, &widths, &centres);
    Item {
        name: ["Back", "Dietro"],
        marks: marks(&own, &widths, &own_cut, &[(3, 150.0)]),
        cut: own_cut,
        piece: own,
        centre: centres,
        pair: false,
    }
}

/// How long the end of the sleeve is, mm.
fn wrist(size: u32) -> f64 {
    220.0 + (f64::from(size) - 44.0) * 1.5
}

fn sleeve(make: &Make) -> Item {
    let by = wider(make.size) * 0.7;
    let half = wrist(make.size) / 2.0;
    let (left, right, top) = (v(-125.0 - by, 112.0), v(125.0 + by, 112.0), v(0.0, 0.0));
    let edges = [
        vec![top, v(-62.0, 36.0), left],
        vec![left, v(-half, 480.0)],
        vec![v(-half, 480.0), v(half, 480.0)],
        vec![v(half, 480.0), right],
        vec![right, v(62.0, 36.0), top],
    ];
    let own = piece(&edges, v(0.0, 270.0), 90.0);
    let widths = [MARGIN; 5];
    let none = vec![None; 5];
    let own_cut = cut(&own, &widths, &none);
    Item {
        name: ["Sleeve", "Manica"],
        marks: marks(&own, &widths, &own_cut, &[(2, half), (1, 180.0)]),
        cut: own_cut,
        piece: own,
        centre: none,
        pair: true,
    }
}

/// The facing of the buttons, from the edge of the lap to `FACING_IN` inside the centre.
fn lap_facing(make: &Make, neck: &Neck) -> Item {
    let line = &neck.front;
    let deep = line[line.len() - 1].y;
    let from = line.iter().position(|p| p.x < FACING_IN).expect("wide");
    let (a, b) = (line[from - 1], line[from]);
    let mut top = vec![a.lerp(b, (a.x - FACING_IN) / (a.x - b.x))];
    top.extend_from_slice(&line[from..]);
    top.push(v(-make.lap, deep));
    let start = top[0];
    let edges = [
        vec![v(-make.lap, deep), v(-make.lap, HEM)],
        vec![v(-make.lap, HEM), v(FACING_IN, HEM)],
        vec![v(FACING_IN, HEM), start],
        top,
    ];
    let own = piece(&edges, v(15.0, 340.0), 28.0);
    let widths = [MARGIN, 20.0, 0.0, MARGIN];
    let none = vec![None; 4];
    Item {
        name: [
            "Button facing \u{2013} Front",
            "Paramontura davanti \u{2013} Davanti",
        ],
        marks: Vec::new(),
        cut: cut(&own, &widths, &none),
        piece: own,
        centre: none,
        pair: true,
    }
}

fn lap_note(make: &Make, neck: &Neck) -> LapNote {
    let deep = neck.front[neck.front.len() - 1].y;
    let step = (HEM - 100.0 - (deep + 60.0)) / 5.0;
    let at = |k: u32| deep + 60.0 + step * f64::from(k);
    LapNote {
        piece: 0,
        edge: 1,
        back: false,
        label: 6,
        lap_mm: make.lap,
        button_mm: 12.0,
        lap_edge: [v(-make.lap, deep), v(-make.lap, HEM)],
        holes: (0..6).map(|k| [v(12.0, at(k)), v(-3.0, at(k))]).collect(),
        buttons: (0..6).map(|k| v(0.0, at(k))).collect(),
        caught: [None; 2],
        faced: [FacingEndNote::Sewn; 2],
        refused: None,
    }
}

/// The strip along a border `ring` mm long, with these marks from its start.
fn strip(ring: f64, height: f64, [lap, overlap]: [f64; 2], at: &[(f64, BandMark)]) -> BandPiece {
    let origin = BandOrigin {
        piece: 0,
        edge: 0,
        place: Place::default(),
        along_mm: 0.0,
    };
    let mut out = BandPiece::new();
    out.height_mm = height;
    out.ring_mm = ring;
    out.lap_mm = lap;
    out.overlap_mm = overlap;
    let len_mm = ring + overlap;
    out.parts.push(mou_pattern::band::BandPart {
        from_mm: 0.0,
        len_mm,
        notches: 0..index(at.len()),
    });
    let of = at.iter().map(|&(s, mark)| mou_pattern::band::BandNotch {
        at_mm: s + lap,
        mark,
        corner: s + lap <= 0.0 || s + lap >= len_mm,
        origins: [origin; 2],
    });
    out.notches.extend(of);
    out
}

fn collar_of(make: &Make, neck: &Neck, ring: f64) -> (Vec<Item>, CollarNote) {
    let shoulder = long(&neck.front);
    let marks_at = [
        (0.0, BandMark::Opening),
        (shoulder, BandMark::Seam(SHOULDER)),
        (0.5 * ring, BandMark::Centre(CentreSide::Back)),
        (ring - shoulder, BandMark::Seam(SHOULDER)),
        (ring, BandMark::Opening),
    ];
    let band = strip(ring, 40.0, [make.lap, 2.0 * make.lap], &marks_at);
    let mut own = CollarPiece::new();
    let input = CollarInput {
        band: &band,
        fall_mm: 45.0,
        button_mm: (make.lap > 0.0).then_some(12.0),
    };
    collar(&input, &mut own).expect("a collar");
    let meets = |mark: BandMark| match mark {
        BandMark::Seam(seam) => BandMeets::Seam(seam),
        BandMark::Centre(CentreSide::Back) => BandMeets::CentreBack,
        BandMark::Centre(CentreSide::Front) | BandMark::Opening => BandMeets::CentreFront,
        BandMark::Joint => BandMeets::Joint,
    };
    let parts = [CollarPart::Stand, CollarPart::Fall];
    let notches = parts.map(|part| {
        let of = own.notches(part).iter().map(|n| CollarNotch {
            edge: n.edge,
            at_mm: n.at_mm,
            corner: n.corner,
            meets: meets(n.mark),
        });
        of.collect::<Vec<_>>()
    });
    let items = parts
        .iter()
        .zip([["Collar stand", "Listino"], ["Collar", "Colletto"]])
        .zip(&notches);
    let items = items.map(|((&part, name), of)| {
        let mut outline = PatternPiece::new();
        own.outline(part, &mut outline);
        let centre = on_centre(4, 1, CentreKind::Fold, CentreSide::Back);
        let widths = [MARGIN, 0.0, MARGIN, MARGIN];
        let own_cut = cut(&outline, &widths, &centre);
        let at: Vec<(u32, f64)> = (of.iter())
            .filter(|n| !n.corner)
            .map(|n| (n.edge, n.at_mm))
            .collect();
        Item {
            name,
            marks: marks(&outline, &widths, &own_cut, &at),
            cut: own_cut,
            piece: outline,
            centre,
            pair: false,
        }
    });
    let items: Vec<Item> = items.collect();
    let note = CollarNote {
        id: 3,
        labels: [COLLAR, COLLAR + 1],
        sewn_mm: ring,
        lap_mm: make.lap,
        fall_mm: 45.0,
        button_mm: input.button_mm,
        stand_top: 2,
        notches,
        hole: own.hole(),
        button: own.button(),
        edges: vec![(0, 0), (1, 0)],
        refused: None,
    };
    (items, note)
}

const OPENING: f64 = 80.0;

fn cuff_of(make: &Make, sleeve: &PatternPiece) -> (Item, Band) {
    let ring = wrist(make.size);
    let mark = if make.open {
        BandMark::Opening
    } else {
        BandMark::Seam(SLEEVE)
    };
    let overlap = if make.open { 20.0 } else { 0.0 };
    let front = BandMark::Seam(SLEEVE);
    let at = if make.open {
        vec![(0.0, mark), (ring, mark)]
    } else {
        vec![(0.0, front), (ring, front)]
    };
    let own = strip(ring, 60.0, [0.0, overlap], &at);
    let mut outline = PatternPiece::new();
    own.outline(0, &mut outline);
    let widths = [MARGIN; 4];
    let none = vec![None; 4];
    let own_cut = cut(&outline, &widths, &none);
    let of = own.notches_of(0).iter().map(|n| BandNotch {
        at_mm: n.at_mm,
        corner: n.corner,
        meets: match n.mark {
            BandMark::Seam(seam) => BandMeets::Seam(seam),
            _ => BandMeets::Opening,
        },
    });
    let notches: Vec<BandNotch> = of.collect();
    let drawn: Vec<(u32, f64)> = (notches.iter())
        .filter(|n| !n.corner)
        .map(|n| (0, n.at_mm))
        .collect();
    let on_seam = |edge: u32, from_end: bool| {
        let line = sleeve.edge_points(edge as usize);
        let (a, b) = (line[0], line[line.len() - 1]);
        let (at, to) = if from_end { (b, a) } else { (a, b) };
        OpeningMark {
            piece: 2,
            at: at + (to - at).normalize() * OPENING,
            along: (b - a).normalize(),
        }
    };
    let band = Band {
        id: 9,
        label: CUFF,
        height_mm: 60.0,
        ring_mm: ring,
        overlap_mm: overlap,
        lap_mm: 0.0,
        opens: make.open.then_some(BandMeets::Seam(SLEEVE)),
        others: false,
        margins_mm: [MARGIN; 2],
        better_shaped: false,
        across: true,
        parts: vec![BandPart {
            fold: own.fold(own.len_mm()),
            notches,
        }],
        edges: vec![(2, 2)],
        cuff: Some(CuffNote {
            pair: true,
            opening: make.open.then(|| CuffOpening {
                seam: SLEEVE,
                mm: OPENING,
                marks: vec![on_seam(1, true), on_seam(3, false)],
                front: make.front,
            }),
        }),
    };
    let item = Item {
        name: ["Cuff", "Polsino"],
        marks: marks(&outline, &widths, &own_cut, &drawn),
        cut: own_cut,
        piece: outline,
        centre: none,
        pair: make.open,
    };
    (item, band)
}

fn seams(items: &[Item]) -> SeamTable {
    let side = |(piece, edge): (u32, u32)| SeamSide {
        piece,
        edge,
        reversed: false,
        twin: false,
    };
    let of = [
        [(0, 5), (1, 1)],
        [(0, 3), (1, 3)],
        [(0, 4), (2, 4)],
        [(1, 2), (2, 0)],
        [(2, 1), (2, 3)],
    ];
    let mut out = SeamTable::default();
    out.seams = (0..)
        .zip(of)
        .map(|(label, sides)| Seam {
            arc: label,
            curve: label,
            kind: SeamKind::Join,
            sides: sides.map(side),
            label,
            len_mm: sides.map(|(p, e)| items[p as usize].piece.edges[e as usize].len_mm),
            fullness: [1.0; 2],
            run: label,
        })
        .collect();
    out.runs = (0..index(of.len()))
        .map(|k| SeamRun {
            curve: k,
            seams: k..k + 1,
            len_mm: [330.0; 2],
            sewn_mm: [330.0; 2],
        })
        .collect();
    out
}

pub fn shirt(make: Make) -> Shirt {
    let ring = SIZES
        .iter()
        .find(|(s, _)| *s == make.size)
        .expect("a size")
        .1;
    let neck = neck(ring);
    let mut items = vec![front(&make, &neck), back(&make, &neck), sleeve(&make)];
    let table = seams(&items);
    let mut laps = Laps::NONE;
    if make.lap > 0.0 {
        items.push(lap_facing(&make, &neck));
        laps.laps.push(lap_note(&make, &neck));
    }
    let mut collars = Collars::NONE;
    if make.collar {
        let (of, mut note) = collar_of(&make, &neck, ring);
        note.refused = make.refused;
        if make.refused.is_none() {
            items.extend(of);
        }
        collars.collars.push(note);
    }
    let mut bands = Bands::NONE;
    if make.cuff {
        let (item, band) = cuff_of(&make, &items[2].piece);
        items.push(item);
        bands.bands.push(band);
    }
    Shirt {
        size: make.size,
        items,
        laps,
        collars,
        bands,
        seams: table,
    }
}

impl Shirt {
    /// Leaves the pieces of the collar without an outline, as in a layer that has not one.
    pub fn empty_collar(&mut self) {
        let own = |item: &&mut Item| ["Listino", "Colletto"].contains(&item.name[1]);
        for item in self.items.iter_mut().filter(own) {
            item.piece.clear();
            item.cut = CutLine::default();
            item.marks.clear();
            item.centre.clear();
        }
    }

    fn pieces(&self, lang: Lang) -> Vec<PrintPiece<'_>> {
        let items = self.items.iter();
        items
            .map(|item| PrintPiece {
                piece: &item.piece,
                cut_line: &item.cut,
                notches: &item.marks,
                name: item.name[usize::from(lang == Lang::It)],
                mirrored_pair: item.pair,
                centre: &item.centre,
                gather: &[],
            })
            .collect()
    }
}

fn meta<'a>(shirt: &'a Shirt, size_label: &'a str, lang: Lang) -> PrintMeta<'a> {
    PrintMeta {
        centres: &[],
        lang,
        title: match lang {
            Lang::En => "Shirt",
            Lang::It => "Camicia",
        },
        size_label,
        body: &[],
        hem: true,
        openings: &[],
        entry: None,
        edging: &[],
        zips: &NO_ZIPS,
        slits: &NO_ZIPS,
        bands: &shirt.bands,
        facings: &NO_FACINGS,
        pockets: &NO_POCKETS,
        laps: &shirt.laps,
        flies: &NO_FLIES,
        collars: &shirt.collars,
        flounces: &NO_FLOUNCES,
    }
}

fn size_word(size: u32, lang: Lang) -> String {
    match lang {
        Lang::En => format!("Size IT {size}"),
        Lang::It => format!("Taglia {size}"),
    }
}

/// [`SHIRT`] as `of` changes it, at every size of [`SIZES`].
pub fn at_every_size(of: impl Fn(Make) -> Make) -> Vec<Shirt> {
    let sizes = SIZES.iter();
    sizes
        .map(|&(size, _)| shirt(of(Make { size, ..SHIRT })))
        .collect()
}

/// What the cover says, and what is on the sheets, one with the other.
pub fn told(pages: &[String]) -> (String, String) {
    let cover = |p: &&String| !p.contains("A1 \u{B7}");
    let count = pages.iter().take_while(cover).count();
    (pages[..count].join(" "), pages[count..].join(" "))
}

/// The words of every page of the print of one size, and its bytes.
pub fn print(shirt: &Shirt, paper: Paper, lang: Lang, file: &str) -> (Vec<String>, Vec<u8>) {
    let pieces = shirt.pieces(lang);
    let mut sheet = Sheet::new();
    let layers = [Layer {
        pieces: &pieces,
        shift: &[],
    }];
    layout_layers(&layers, paper, &mut SheetWorkspace::new(), &mut sheet).expect("a layout");
    let mut bytes = Vec::new();
    let label = size_word(shirt.size, lang);
    let meta = meta(shirt, &label, lang);
    write_pdf(&pieces, &shirt.seams, &sheet, &meta, &mut bytes).expect("a pdf");
    (read(&bytes, file), bytes)
}

/// The same of the sizes `shirts`, nested: all have the same pieces, without an outline where a
/// size has not one.
pub fn nested(shirts: &[Shirt], paper: Paper, lang: Lang, file: &str) -> (Vec<String>, Vec<u8>) {
    let pieces: Vec<Vec<PrintPiece<'_>>> = shirts.iter().map(|s| s.pieces(lang)).collect();
    // The strips of the cuffs stand on their left end: there the sizes are the same.
    let reach = |of: &[PrintPiece<'_>]| of.last().map_or(0.0, |p| p.piece.bbox[1].y);
    let moved: Vec<Vec<DVec2>> = pieces
        .iter()
        .zip(shirts)
        .map(|(of, shirt)| {
            let mut shift = vec![DVec2::ZERO; of.len()];
            if let (Some(last), false) = (shift.last_mut(), shirt.bands.bands.is_empty()) {
                last.y = reach(&pieces[0]) - reach(of);
            }
            shift
        })
        .collect();
    let layers: Vec<Layer<'_>> = pieces
        .iter()
        .zip(&moved)
        .map(|(pieces, shift)| Layer { pieces, shift })
        .collect();
    let mut sheet = Sheet::new();
    layout_layers(&layers, paper, &mut SheetWorkspace::new(), &mut sheet).expect("a layout");
    let n = shirts.len();
    let sizes: Vec<u32> = shirts.iter().map(|s| s.size).collect();
    let bands: Vec<&Bands> = shirts.iter().map(|s| &s.bands).collect();
    let laps: Vec<&Laps> = shirts.iter().map(|s| &s.laps).collect();
    let collars: Vec<&Collars> = shirts.iter().map(|s| &s.collars).collect();
    let nested = NestedSizes {
        sizes: &sizes,
        hems: &vec![true; n],
        openings: &vec![&[][..]; n],
        zips: &vec![&NO_ZIPS; n],
        slits: &vec![&NO_ZIPS; n],
        entries: &vec![None; n],
        edging: &vec![&[][..]; n],
        bands: &bands,
        facings: &vec![&NO_FACINGS; n],
        pockets: &vec![&NO_POCKETS; n],
        laps: &laps,
        flies: &vec![&NO_FLIES; n],
        collars: &collars,
        flounces: &vec![&NO_FLOUNCES; n],
    };
    let label = match lang {
        Lang::En => "Sizes IT 38\u{2013}54",
        Lang::It => "Taglie 38\u{2013}54",
    };
    let mut bytes = Vec::new();
    let meta = meta(&shirts[0], label, lang);
    write_nested_pdf(
        &layers,
        &nested,
        &shirts[0].seams,
        &sheet,
        &meta,
        &mut bytes,
    )
    .expect("a pdf");
    (read(&bytes, file), bytes)
}

/// The words of every page; the print goes in `MOU_COLLAR_OUT` too.
fn read(bytes: &[u8], file: &str) -> Vec<String> {
    if let Some(out) = std::env::var_os("MOU_COLLAR_OUT") {
        std::fs::create_dir_all(&out).expect("a folder");
        std::fs::write(std::path::Path::new(&out).join(file), bytes).expect("a file");
    }
    let text: String = bytes.iter().map(|&b| char::from(b)).collect();
    let pages = text.split("\nstream\n").skip(1);
    pages
        .map(|page| {
            let page = page.split("\nendstream").next().unwrap_or_default();
            let mut said: Vec<String> = Vec::new();
            for line in page.lines().filter(|l| l.ends_with(" Tj")) {
                let of = line.trim_end_matches(" Tj");
                let of = of.strip_prefix('(').and_then(|of| of.strip_suffix(')'));
                said.push(plain(of.unwrap_or_default()));
            }
            said.join(" ")
        })
        .collect()
}

/// A string of the file without its escapes.
fn plain(of: &str) -> String {
    let mut out = String::new();
    let mut rest = of.chars();
    while let Some(c) = rest.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let Some(first) = rest.next() else { break };
        let Some(high) = first.to_digit(8) else {
            out.push(first);
            continue;
        };
        let code = rest.by_ref().take(2).filter_map(|c| c.to_digit(8));
        let code = code.fold(high, |all, d| all * 8 + d);
        out.push(match code {
            0o226 => '\u{2013}',
            0o222 => '\u{2019}',
            0o223 => '\u{201C}',
            0o224 => '\u{201D}',
            code => char::from_u32(code).unwrap_or('?'),
        });
    }
    out
}

pub fn in_order(text: &str, words: &[&str]) {
    let mut from = 0;
    for w in words {
        let at = text[from..].find(w);
        from +=
            at.unwrap_or_else(|| panic!("{w:?} not after {:?} in {text}", &text[..from])) + w.len();
    }
}

pub fn count(page: &str, word: &str) -> usize {
    page.split(' ').filter(|w| *w == word).count()
}
