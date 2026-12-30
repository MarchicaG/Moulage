//! The facing of a neckline in the PDF (M8, `docs/plans/M8-paramontura.md`), on a garment made by
//! hand: a front on the fold and a back that opens at its centre, cut as rings of a circle.
//!
//! With `MOU_FACING_OUT` the prints are written there, to be looked at.

use std::f64::consts::{FRAC_PI_2, PI};

use glam::DVec2;
use mou_io::lang::Lang;
use mou_io::pdf::{
    Bands, EdgingKind, Facing, FacingEndNote, FacingPartNote, FacingRefusal, Facings, NestedSizes,
    Opening, PrintMeta, Zip, ZipEdge, ZipPlace, Zips, write_nested_pdf, write_pdf,
};
use mou_pattern::allowance::CutLine;
use mou_pattern::outline::{CentreKind, PatternEdge, PatternPiece};
use mou_pattern::piece::RimKind;
use mou_pattern::seams::{Seam, SeamKind, SeamRun, SeamSide, SeamTable};
use mou_pattern::sheet::{
    CentreSide, Layer, Paper, PrintCentre, PrintPiece, Sheet, SheetWorkspace, layout,
};

const STEPS: u32 = 24;
static NO_ZIPS: Zips = Zips::NONE;
static NO_BANDS: Bands = Bands::NONE;
static NO_LAPS: mou_io::pdf::Laps = mou_io::pdf::Laps::NONE;
static NO_FLIES: mou_io::pdf::Flies = mou_io::pdf::Flies::NONE;
static NO_FLOUNCES: mou_io::pdf::Flounces = mou_io::pdf::Flounces::NONE;
static NO_COLLARS: mou_io::pdf::Collars = mou_io::pdf::Collars::NONE;
static NO_POCKETS: mou_io::pdf::Pockets = mou_io::pdf::Pockets::NONE;

type Centres = [Option<PrintCentre>; 4];

/// A quarter of a ring from `r0` to `r1`, `from` radians on: edge 0 along `r0`, then the end, the
/// edge along `r1` and the first end. `margins`: of the four edges, 0 for one on the fold.
fn quarter(r: [f64; 2], from: f64, margins: [f64; 4]) -> (PatternPiece, CutLine) {
    let to = from + FRAC_PI_2;
    let dir = |a: f64| DVec2::new(a.cos(), a.sin());
    let arc = |r: f64, a: f64, b: f64| {
        (0..=STEPS).map(move |k| dir(a + (b - a) * f64::from(k) / f64::from(STEPS)) * r)
    };
    let ring = |r: [f64; 2], out: [f64; 2]| {
        let mut all: Vec<DVec2> = arc(r[0], from, to).collect();
        let n = all.len();
        all.extend(arc(r[1], to, from));
        // The margins of the ends: the corners go out square to them.
        let ends = [dir(from - FRAC_PI_2) * out[0], dir(to + FRAC_PI_2) * out[1]];
        all[n - 1] += ends[1];
        all[n] += ends[1];
        all[0] += ends[0];
        let last = all.len() - 1;
        all[last] += ends[0];
        all.push(all[0]);
        all
    };
    let n = STEPS + 1;
    let edge = |arc: u32, line: std::ops::Range<u32>, len_mm: f64| PatternEdge {
        arc,
        curve: arc,
        kind: RimKind::Free,
        line,
        len_mm,
    };
    let points = ring(r, [0.0; 2]);
    let bounds = |all: &[DVec2]| {
        let first = [all[0]; 2];
        all.iter().fold(first, |b, p| [b[0].min(*p), b[1].max(*p)])
    };
    let wide = r[1] - r[0];
    let mid = dir(from + PI / 4.0) * f64::midpoint(r[0], r[1]);
    let up = DVec2::new(0.0, (wide * 0.4).min(60.0));
    let piece = PatternPiece {
        rim_at: vec![0, n - 1, n, 2 * n - 1, 2 * n],
        edges: vec![
            edge(0, 0..n, r[0] * FRAC_PI_2),
            edge(1, n - 1..n + 1, wide),
            edge(2, n..2 * n, r[1] * FRAC_PI_2),
            edge(3, 2 * n - 1..2 * n + 1, wide),
        ],
        bbox: bounds(&points),
        grain: [mid + up, mid - up],
        label_at: mid,
        label_room_mm: wide / 2.0,
        points,
        ..PatternPiece::default()
    };
    let points = ring(
        [r[0] - margins[0], r[1] + margins[2]],
        [margins[3], margins[1]],
    );
    let cut = CutLine {
        bbox: bounds(&points),
        points,
        grain: piece.grain,
        darts: Vec::new(),
        fold: (margins[1] == 0.0).then(|| {
            let end = dir(to);
            [end * (r[0] - margins[0]), end * (r[1] + margins[2])]
        }),
    };
    (piece, cut)
}

struct Garment {
    items: Vec<(&'static str, PatternPiece, CutLine, Centres)>,
    facings: Facings,
    seams: SeamTable,
    openings: Vec<Opening>,
}

/// A garment whose neckline is a circle of radius `r`, with its facing 60 mm wide.
fn garment(r: f64) -> Garment {
    let centre = |kind, side| Some(PrintCentre { kind, side });
    let fold: Centres = [
        None,
        centre(CentreKind::Fold, CentreSide::Front),
        None,
        None,
    ];
    let open: Centres = [None, None, None, centre(CentreKind::Seam, CentreSide::Back)];
    let bare: Centres = [None; 4];
    let mut items = Vec::new();
    for (name, long, inner, back) in [
        ("Davanti", 330.0, 10.0, open),
        ("Dietro", 330.0, 10.0, open),
        ("Paramontura scollo \u{2013} Davanti", 60.0, 0.0, bare),
        ("Paramontura scollo \u{2013} Dietro", 60.0, 0.0, bare),
    ] {
        let front = name.ends_with("Davanti");
        let (from, end, centre) = if front {
            (0.0, 0.0, fold)
        } else {
            (-FRAC_PI_2, 10.0, back)
        };
        let (piece, cut) = quarter([r, r + long], from, [10.0, end, inner, 10.0]);
        items.push((name, piece, cut, centre));
    }
    let side = |piece, edge, twin| SeamSide {
        piece,
        edge,
        reversed: false,
        twin,
    };
    let seam = |label: u32, kind, sides| Seam {
        arc: label,
        curve: label,
        kind,
        sides,
        label,
        len_mm: [330.0; 2],
        fullness: [1.0; 2],
        run: label,
    };
    let mut seams = SeamTable::default();
    seams.seams = vec![
        seam(0, SeamKind::Join, [side(0, 3, false), side(1, 1, false)]),
        seam(1, SeamKind::Join, [side(1, 3, false), side(1, 3, true)]),
    ];
    seams.runs = (0..2)
        .map(|k| SeamRun {
            curve: k,
            seams: k..k + 1,
            len_mm: [330.0; 2],
            sewn_mm: [330.0; 2],
        })
        .collect();
    let end = [
        FacingEndNote::Turned { left_only: false },
        FacingEndNote::Sewn,
    ];
    let part = |ends, darts_mm| FacingPartNote { ends, darts_mm };
    let facings = Facings {
        facings: vec![Facing {
            id: 7,
            label: 2,
            at: Some(EdgingKind::Neckline),
            width_mm: 60.0,
            ring_mm: r * 2.0 * PI,
            parts: vec![
                part([FacingEndNote::Sewn, FacingEndNote::Fold], vec![70.0]),
                part(end, vec![]),
            ],
            sewn_edges: vec![(0, 0), (1, 0)],
            refused: None,
        }],
    };
    let openings = vec![Opening {
        run: 1,
        open_mm: 180.0,
        total_mm: 180.0,
        whole: true,
        back: true,
        mark: None,
    }];
    Garment {
        items,
        facings,
        seams,
        openings,
    }
}

impl Garment {
    fn pieces(&self) -> Vec<PrintPiece<'_>> {
        let items = self.items.iter();
        items
            .map(|(name, piece, cut_line, centre)| PrintPiece {
                piece,
                cut_line,
                notches: &[],
                name,
                mirrored_pair: name.ends_with("Dietro"),
                centre,
                gather: &[],
            })
            .collect()
    }

    fn meta(&self) -> PrintMeta<'_> {
        PrintMeta {
            lang: Lang::It,
            title: "Prova",
            size_label: "Taglia 44",
            body: &[],
            hem: true,
            centres: &[],
            openings: &self.openings,
            entry: None,
            edging: &[],
            zips: &NO_ZIPS,
            slits: &NO_ZIPS,
            bands: &NO_BANDS,
            facings: &self.facings,
            pockets: &NO_POCKETS,
            laps: &NO_LAPS,
            flies: &NO_FLIES,
            collars: &NO_COLLARS,
            flounces: &NO_FLOUNCES,
        }
    }

    fn print(&self, paper: Paper, file: &str) -> Vec<String> {
        let pieces = self.pieces();
        let mut sheet = Sheet::new();
        layout(&pieces, paper, &mut SheetWorkspace::new(), &mut sheet).expect("a layout");
        let mut bytes = Vec::new();
        write_pdf(&pieces, &self.seams, &sheet, &self.meta(), &mut bytes).expect("a pdf");
        read(&bytes, file)
    }
}

/// The words of every page; the print goes in `MOU_FACING_OUT` too.
fn read(bytes: &[u8], file: &str) -> Vec<String> {
    if let Some(out) = std::env::var_os("MOU_FACING_OUT") {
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
                let of = of.unwrap_or_default();
                let of = of.replace("\\(", "(").replace("\\)", ")");
                said.push(of.replace("\\226", "\u{2013}"));
            }
            said.join(" ")
        })
        .collect()
}

fn in_order(text: &str, words: &[&str]) {
    let mut from = 0;
    for w in words {
        let at = text[from..].find(w);
        from += at.unwrap_or_else(|| panic!("{w:?} not after {:?} in {text}", &text[..from]));
    }
}

#[test]
fn the_pieces_say_what_they_are() {
    let pages = garment(95.0).print(Paper::A0, "mano_a0.pdf");
    let sheets = pages.last().expect("a sheet");
    for said in [
        "Paramontura scollo Davanti",
        "Paramontura scollo Dietro",
        "+ 1 in tela adesiva",
        "+ 2 in tela adesiva",
        "ripiega 1,5 cm",
        "unisci (cucitura A)",
        "pince",
    ] {
        assert!(sheets.contains(said), "{said:?} not in {sheets}");
    }
    // On the two pieces of the garment and on the two of the facing.
    let letters = sheets.split(' ').filter(|w| *w == "C").count();
    assert_eq!(letters, 4, "{sheets}");
}

#[test]
fn the_cover_tells_how_to_sew_it() {
    let pages = garment(95.0).print(Paper::A4Tiled, "mano_a4.pdf");
    let cover = pages[..2].join(" ");
    in_order(
        &cover,
        &[
            "Paramontura scollo \u{2013} Davanti: tagliare 1",
            "+ 1 in tela adesiva",
            "cm di tela adesiva alta 90 cm",
            "Paramontura",
        ],
    );
    in_order(
        &cover,
        &[
            "Cuci A con A",
            "cerniera",
            "stira la tela adesiva",
            "Unisci i pezzi di ogni",
            "zigzag",
            "Cuci C con C",
            "dritto contro dritto",
            "Rifila a 5 mm",
            "sottopunto",
            "Rivolta la paramontura",
            "nastro",
            "Fai l'orlo",
        ],
    );
}

#[test]
fn a_facing_that_is_refused_says_why_and_has_no_step() {
    let mut g = garment(95.0);
    g.items.truncate(2);
    let facing = &mut g.facings.facings[0];
    facing.refused = Some(FacingRefusal::Narrow);
    facing.parts.clear();
    facing.sewn_edges.clear();
    let cover = g.print(Paper::A0, "mano_rifiuto.pdf")[0].clone();
    assert!(cover.contains("manca la paramontura (scollo)"), "{cover}");
    assert!(cover.contains("striscia in sbieco"), "{cover}");
    assert!(!cover.contains("tela adesiva"), "{cover}");
}

#[test]
fn every_size_has_its_own_measures() {
    let all = [garment(110.0), garment(95.0)];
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
    let openings: Vec<&[Opening]> = all.iter().map(|g| &g.openings[..]).collect();
    let facings: Vec<&Facings> = all.iter().map(|g| &g.facings).collect();
    let sizes = NestedSizes {
        sizes: &[46, 44],
        hems: &[true; 2],
        openings: &openings,
        zips: &[&NO_ZIPS; 2],
        slits: &[&NO_ZIPS; 2],
        entries: &[None; 2],
        edging: &[&[][..]; 2],
        bands: &[&NO_BANDS; 2],
        facings: &facings,
        pockets: &[&NO_POCKETS; 2],
        laps: &[&NO_LAPS; 2],
        flies: &[&NO_FLIES; 2],
        collars: &[&NO_COLLARS; 2],
        flounces: &[&NO_FLOUNCES; 2],
    };
    let mut bytes = Vec::new();
    let meta = all[0].meta();
    write_nested_pdf(&layers, &sizes, &all[0].seams, &sheet, &meta, &mut bytes).expect("a pdf");
    let pages = read(&bytes, "mano_taglie.pdf");
    let cover = pages[..pages.len() - 1].join(" ");
    assert!(cover.contains("per la 46"), "{cover}");
    assert!(cover.contains("larga 6 cm"), "{cover}");
    // One size short of facings is no print.
    let short = NestedSizes {
        facings: &facings[..1],
        ..sizes
    };
    assert!(write_nested_pdf(&layers, &short, &all[0].seams, &sheet, &meta, &mut bytes).is_err());
}

#[test]
fn a_seam_open_on_one_side_says_which() {
    for (place, said) in [
        (ZipPlace::Left, "a sinistra ripiega 1,5 cm, a destra unisci"),
        (
            ZipPlace::Right,
            "a destra ripiega 1,5 cm, a sinistra unisci",
        ),
    ] {
        let mut g = garment(95.0);
        let one_side = FacingEndNote::Turned { left_only: true };
        g.facings.facings[0].parts[0].ends[0] = one_side;
        g.facings.facings[0].parts[1].ends[1] = one_side;
        let edge = |piece, edge| ZipEdge {
            zip: 0,
            seam: 0,
            piece,
            edge,
            open_mm: [0.0, 200.0],
            margin_mm: 10.0,
            whole: false,
        };
        let zips = Zips {
            zips: vec![Zip {
                id: 0,
                place,
                cm: 20,
                short: false,
                asked_cm: None,
                upright: false,
                stops: [false, true],
            }],
            edges: vec![edge(0, 3), edge(1, 1)],
            ..Zips::NONE
        };
        let pieces = g.pieces();
        let mut sheet = Sheet::new();
        layout(&pieces, Paper::A0, &mut SheetWorkspace::new(), &mut sheet).expect("a layout");
        let meta = PrintMeta {
            lang: Lang::It,
            zips: &zips,
            ..g.meta()
        };
        let mut bytes = Vec::new();
        write_pdf(&pieces, &g.seams, &sheet, &meta, &mut bytes).expect("a pdf");
        let pages = read(&bytes, "mano_lato.pdf");
        let sheets = pages.last().expect("a sheet");
        assert!(sheets.contains(said), "{said:?} not in {sheets}");
    }
}
