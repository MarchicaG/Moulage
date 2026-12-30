//! The pockets in the PDF (M8, `docs/plans/M8-tasche.md`), on a skirt made by hand: a front on the
//! fold and a back in two halves, straight at the centre and slanting at the side.
//!
//! With `MOU_POCKET_OUT` the prints are written there, to be looked at.

use glam::DVec2;
use mou_io::lang::Lang;
use mou_io::pdf::{
    Bands, Facings, NestedSizes, PocketNote, PocketRefusal, Pockets, PrintMeta, Zip, ZipEdge,
    ZipPlace, ZipStop, Zips, write_nested_pdf, write_pdf,
};
use mou_pattern::allowance::{CutLine, NotchMark, NotchMarkKind};
use mou_pattern::outline::{CentreKind, PatternEdge, PatternPiece};
use mou_pattern::piece::RimKind;
use mou_pattern::pocket::{PocketInput, PocketWorkspace, pocket_bag};
use mou_pattern::seams::{Seam, SeamKind, SeamRun, SeamSide, SeamTable};
use mou_pattern::sheet::{
    CentreSide, Layer, Paper, PrintCentre, PrintPiece, Sheet, SheetWorkspace, layout,
};

static NO_LAPS: mou_io::pdf::Laps = mou_io::pdf::Laps::NONE;
static NO_FLIES: mou_io::pdf::Flies = mou_io::pdf::Flies::NONE;
static NO_FLOUNCES: mou_io::pdf::Flounces = mou_io::pdf::Flounces::NONE;
static NO_COLLARS: mou_io::pdf::Collars = mou_io::pdf::Collars::NONE;

static NO_ZIPS: Zips = Zips::NONE;
static NO_BANDS: Bands = Bands::NONE;
static NO_FACINGS: Facings = Facings::NONE;

/// The stretch sewn to the bag, mm from the waist along the side.
const STRETCH: [f64; 2] = [70.0, 260.0];

fn bounds(all: &[DVec2]) -> [DVec2; 2] {
    let first = [all[0]; 2];
    all.iter().fold(first, |b, p| [b[0].min(*p), b[1].max(*p)])
}

/// The cutting line of a piece whose outline has the inside on its left (y down): each side moved
/// out by its margin.
fn cut(piece: &PatternPiece, margin: impl Fn(usize) -> f64, fold: bool) -> CutLine {
    let mut pts = piece.points.clone();
    pts.pop();
    pts.dedup_by(|a, b| a.distance(*b) < 1e-3);
    let n = pts.len();
    let out = |k: usize| {
        let d = (pts[(k + 1) % n] - pts[k % n]).normalize();
        DVec2::new(-d.y, d.x)
    };
    // Which edge the side from point k is on.
    let edge = |k: usize| {
        let mid = pts[k % n].midpoint(pts[(k + 1) % n]);
        let on = |e: &PatternEdge| {
            let line = &piece.points[e.line.start as usize..e.line.end as usize];
            line.windows(2)
                .any(|w| w[0].midpoint(w[1]).distance(mid) < 1e-3)
        };
        piece.edges.iter().position(on).unwrap_or(0)
    };
    let mut points: Vec<DVec2> = (0..n)
        .map(|k| {
            let before = (k + n - 1) % n;
            let (a, b) = (out(before), out(k));
            let (ma, mb) = (margin(edge(before)), margin(edge(k)));
            let det = a.perp_dot(b);
            if det.abs() < 0.05 {
                return pts[k] + a * ma.max(mb);
            }
            // Where the two moved lines meet.
            pts[k] + DVec2::new(ma * b.y - mb * a.y, mb * a.x - ma * b.x) / det
        })
        .collect();
    points.push(points[0]);
    CutLine {
        bbox: bounds(&points),
        grain: piece.grain,
        darts: Vec::new(),
        fold: fold.then(|| [points[0], points[1]]),
        points,
    }
}

/// Half a skirt with its centre on the left: edge 0 the centre, 1 the hem, 2 the side from the hem
/// up, 3 the waist.
fn half(wide: f64) -> PatternPiece {
    let points = vec![
        DVec2::ZERO,
        DVec2::new(0.0, 600.0),
        DVec2::new(wide + 60.0, 600.0),
        DVec2::new(wide, 0.0),
        DVec2::ZERO,
    ];
    let edge = |k: u32| {
        let line = &points[k as usize..k as usize + 2];
        PatternEdge {
            arc: k,
            curve: k,
            kind: RimKind::Free,
            line: k..k + 2,
            len_mm: line[0].distance(line[1]),
        }
    };
    PatternPiece {
        edges: (0..4).map(edge).collect(),
        rim_at: vec![0, 1, 2, 3, 4],
        bbox: bounds(&points),
        grain: [DVec2::new(60.0, 400.0), DVec2::new(60.0, 100.0)],
        label_at: DVec2::new(wide / 2.0, 380.0),
        label_room_mm: 90.0,
        points,
        ..PatternPiece::default()
    }
}

type Item = (
    &'static str,
    PatternPiece,
    CutLine,
    Vec<NotchMark>,
    [Option<PrintCentre>; 4],
);

struct Skirt {
    items: Vec<Item>,
    pockets: Pockets,
    seams: SeamTable,
}

fn skirt(wide: f64, both: bool) -> Skirt {
    let mut items: Vec<Item> = Vec::new();
    for (name, kind, side) in [
        ("Davanti", CentreKind::Fold, CentreSide::Front),
        ("Dietro", CentreKind::Seam, CentreSide::Back),
    ] {
        let piece = half(wide);
        let fold = kind == CentreKind::Fold;
        let margin = |e: usize| [if fold { 0.0 } else { 10.0 }, 30.0, 15.0, 10.0][e];
        let cut = cut(&piece, margin, fold);
        let long = piece.edges[2].len_mm;
        let [low, high] = [piece.points[2], piece.points[3]];
        let along = (high - low).normalize();
        let out = DVec2::new(-along.y, along.x);
        let notch = |mm: f64| NotchMark {
            notch: 0,
            from: low + along * (long - mm) + out * 15.0,
            to: low + along * (long - mm) + out * 3.0,
            kind: NotchMarkKind::Snip,
        };
        let centre = Some(PrintCentre { kind, side });
        items.push((
            name,
            piece,
            cut,
            STRETCH.map(notch).to_vec(),
            [centre, None, None, None],
        ));
    }
    let mut bag = PatternPiece::default();
    let input = PocketInput {
        outline: &items[0].1,
        edge: 2,
        span_mm: STRETCH,
        top_first: false,
    };
    pocket_bag(&input, &mut PocketWorkspace::new(), &mut bag).expect("a bag");
    let line = cut(&bag, |e| [15.0, 10.0][e], false);
    let names = ["Sacco tasca sinistra", "Sacco tasca destra"];
    for name in names.into_iter().skip(usize::from(!both)) {
        items.push((name, bag.clone(), line.clone(), vec![], [None; 4]));
    }
    let long = items[0].1.edges[2].len_mm;
    let side = |piece, edge, twin| SeamSide {
        piece,
        edge,
        reversed: false,
        twin,
    };
    let seam = |label: u32, sides, mm| Seam {
        arc: label,
        curve: label,
        kind: SeamKind::Join,
        sides,
        label,
        len_mm: [mm; 2],
        fullness: [1.0; 2],
        run: label,
    };
    let mut seams = SeamTable::default();
    seams.seams = vec![
        seam(0, [side(0, 2, false), side(1, 2, false)], long),
        seam(1, [side(1, 0, false), side(1, 0, true)], 600.0),
    ];
    seams.runs = (0..2)
        .map(|k| SeamRun {
            curve: k,
            seams: k..k + 1,
            len_mm: [600.0; 2],
            sewn_mm: [600.0; 2],
        })
        .collect();
    let on = [long - STRETCH[1], long - STRETCH[0]];
    let pockets = Pockets {
        pockets: vec![PocketNote {
            id: 4,
            label: 2,
            seam: 0,
            below: None,
            both,
            right_only: !both,
            open_mm: [20.0, 170.0],
            sewn: vec![(0, 2, on), (1, 2, on)],
            margin_mm: 15.0,
            refused: None,
        }],
    };
    Skirt {
        items,
        pockets,
        seams,
    }
}

impl Skirt {
    fn pieces(&self) -> Vec<PrintPiece<'_>> {
        let items = self.items.iter();
        items
            .map(|(name, piece, cut_line, notches, centre)| PrintPiece {
                piece,
                cut_line,
                notches,
                name,
                mirrored_pair: *name != "Davanti",
                centre,
                gather: &[],
            })
            .collect()
    }

    fn meta<'a>(&'a self, zips: &'a Zips) -> PrintMeta<'a> {
        PrintMeta {
            lang: Lang::It,
            title: "Prova",
            size_label: "Taglia 44",
            body: &[],
            hem: true,
            centres: &[],
            openings: &[],
            entry: None,
            edging: &[],
            zips,
            slits: &NO_ZIPS,
            bands: &NO_BANDS,
            facings: &NO_FACINGS,
            pockets: &self.pockets,
            laps: &NO_LAPS,
            flies: &NO_FLIES,
            collars: &NO_COLLARS,
            flounces: &NO_FLOUNCES,
        }
    }

    /// The words of every page, and how many circles there are on the sheets.
    fn print(&self, zips: &Zips, paper: Paper, file: &str) -> Vec<String> {
        let pieces = self.pieces();
        let mut sheet = Sheet::new();
        layout(&pieces, paper, &mut SheetWorkspace::new(), &mut sheet).expect("a layout");
        let mut bytes = Vec::new();
        let meta = self.meta(zips);
        write_pdf(&pieces, &self.seams, &sheet, &meta, &mut bytes).expect("a pdf");
        read(&bytes, file)
    }

    /// A slit on the left side, `up` mm from the waist at its top.
    fn left_slit(&self, up: f64) -> Zips {
        let mut slit = self.left_zip();
        let line = &self.items[0].1;
        let long = line.edges[2].len_mm;
        let along = (line.points[3] - line.points[2]).normalize();
        slit.zips[0].stops = [true, false];
        for e in &mut slit.edges {
            e.open_mm = [0.0, long - up];
        }
        for s in &mut slit.stops {
            s.at = line.points[2] + along * (long - up);
            s.lower = false;
        }
        slit
    }

    /// A zip 20 cm down the left side.
    fn left_zip(&self) -> Zips {
        let line = &self.items[0].1;
        let long = line.edges[2].len_mm;
        let along = (line.points[3] - line.points[2]).normalize();
        Zips {
            zips: vec![Zip {
                id: 9,
                place: ZipPlace::Left,
                cm: 20,
                short: false,
                asked_cm: None,
                upright: true,
                stops: [false, true],
            }],
            edges: (0..2)
                .map(|piece| ZipEdge {
                    zip: 0,
                    seam: 0,
                    piece,
                    edge: 2,
                    open_mm: [long - 200.0, long],
                    margin_mm: 15.0,
                    whole: false,
                })
                .collect(),
            stops: (0..2)
                .map(|piece| ZipStop {
                    zip: 0,
                    seam: 0,
                    piece,
                    at: line.points[2] + along * (long - 200.0),
                    lower: true,
                })
                .collect(),
            ..Zips::NONE
        }
    }
}

/// The words of every page; the print goes in `MOU_POCKET_OUT` too.
fn read(bytes: &[u8], file: &str) -> Vec<String> {
    if let Some(out) = std::env::var_os("MOU_POCKET_OUT") {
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
                said.push(of.replace("\\(", "(").replace("\\)", ")"));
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

fn count(text: &str, word: &str) -> usize {
    text.split(' ').filter(|w| *w == word).count()
}

#[test]
fn the_pieces_and_the_steps_of_two_pockets() {
    let pages = skirt(230.0, true).print(&NO_ZIPS, Paper::A0, "mano-due-a0.pdf");
    let (cover, sheets) = pages.split_at(pages.len() - 1);
    let (cover, sheets) = (cover.join(" "), &sheets[0]);
    // Front, back and two bags.
    assert_eq!(count(sheets, "C"), 4, "{sheets}");
    assert_eq!(sheets.matches("cuci a 1 cm dal bordo").count(), 2);
    assert_eq!(sheets.matches("apertura tasca, 15 cm").count(), 2);
    in_order(
        &cover,
        &[
            "Sacco tasca sinistra: tagliare 2: uno in specchio",
            "Sacco tasca destra: tagliare 2",
            "ai due fianchi",
            "in fodera",
            "1. Prepara la tasca C prima di chiudere il fianco. Si fa allo stesso modo",
            "tacche del sacco all'altezza dei due cerchietti doppi. ",
            "cuci a 1 cm dal bordo tagliato",
            "2. Apri ogni sacco",
            "sottopunto",
            "3. Cuci A con A. Tieni i due sacchi",
            "cerchietto doppio",
            "4. Chiudi la tasca",
            "5. Gira il sacco verso il davanti",
            "cuci B con B",
            "Fai l'orlo",
        ],
    );
}

#[test]
fn a_zip_on_the_left_leaves_the_right() {
    let skirt = skirt(230.0, false);
    let zips = skirt.left_zip();
    let pages = skirt.print(&zips, Paper::A4Tiled, "mano-destra-a4.pdf");
    let cover = pages.iter().take(3).cloned().collect::<Vec<_>>().join(" ");
    in_order(
        &cover,
        &[
            "solo a destra: a sinistra c'\\350 la cerniera",
            "solo sul lato destro",
            "a destra tutto tranne la tasca, a sinistra",
            "A destra tieni i due sacchi",
            "Chiudi la tasca",
        ],
    );
    let pages = skirt.print(&zips, Paper::A0, "mano-destra-a0.pdf");
    let sheets = pages.last().expect("a sheet");
    assert_eq!(
        sheets
            .matches("apertura tasca, 15 cm, solo a destra")
            .count(),
        2,
        "{sheets}"
    );
}

#[test]
fn a_pocket_that_is_refused_says_why_and_has_no_step() {
    let mut skirt = skirt(230.0, true);
    skirt.items.truncate(2);
    let pocket = &mut skirt.pockets.pockets[0];
    pocket.refused = Some(PocketRefusal::Short);
    pocket.sewn.clear();
    let cover = skirt.print(&NO_ZIPS, Paper::A0, "mano-rifiuto.pdf")[0].clone();
    in_order(&cover, &["manca la tasca", "allunga il capo"]);
    assert!(!cover.contains("sacco verso"), "{cover}");
    assert!(!cover.contains("in fodera"), "{cover}");
}

#[test]
fn a_slit_that_starts_at_a_circle_of_the_pocket_says_so() {
    let skirt = skirt(230.0, false);
    // The second circle is 240 mm down.
    for (up, shared) in [(240.0, true), (246.0, true), (250.0, false)] {
        let slit = skirt.left_slit(up);
        let pieces = skirt.pieces();
        let mut sheet = Sheet::new();
        layout(&pieces, Paper::A0, &mut SheetWorkspace::new(), &mut sheet).expect("a layout");
        let mut bytes = Vec::new();
        let meta = PrintMeta {
            lang: Lang::It,
            slits: &slit,
            ..skirt.meta(&NO_ZIPS)
        };
        write_pdf(&pieces, &skirt.seams, &sheet, &meta, &mut bytes).expect("a pdf");
        let pages = read(&bytes, "mano-spacco-a0.pdf");
        let (sheets, cover) = pages.split_last().expect("a sheet");
        let cover = cover.join(" ");
        let note = "dello spacco (\\350 il secondo cerchietto doppio della tasca): sotto";
        assert_eq!(cover.contains(note), shared, "{up}: {cover}");
        let said = sheets.matches("fin qui lo spacco, a sinistra").count();
        assert_eq!(said, if shared { 2 } else { 0 }, "{up}: {sheets}");
    }
}

/// A zip that ends at the second circle at one of the two sizes: the step says it for that one.
#[test]
fn a_circle_is_shared_at_the_sizes_where_it_is() {
    let all = [skirt(250.0, false), skirt(230.0, false)];
    let zips = [all[0].left_zip(), {
        let mut zip = all[1].left_slit(240.0);
        zip.zips[0].stops = [false, true];
        for (e, s) in zip.edges.iter_mut().zip(&mut zip.stops) {
            let long = all[1].items[0].1.edges[2].len_mm;
            e.open_mm = [long - 240.0, long];
            s.lower = true;
        }
        zip
    }];
    let pages = nested(&all, &[&zips[0], &zips[1]], "mano-taglie-cerniera-a0.pdf");
    let (sheets, cover) = pages.split_last().expect("a sheet");
    let cover = cover.join(" ");
    in_order(
        &cover,
        &[
            "Taglia 44: cuci A con A: a destra tutto tranne la tasca, a sinistra dal basso fino al \
             secondo cerchietto doppio della tua taglia; sopra",
            "Taglia 46: cuci A con A: a destra tutto tranne la tasca, a sinistra dal basso fino al \
             cerchietto della tua taglia; sopra",
        ],
    );
    let said = sheets
        .matches("fin qui la cerniera, a sinistra, taglia 44")
        .count();
    assert_eq!(said, 2, "{sheets}");
}

#[test]
fn every_size_has_its_own_circles() {
    let all = [skirt(250.0, true), skirt(230.0, true)];
    let pages = nested(&all, &[&NO_ZIPS; 2], "mano-taglie-a0.pdf");
    let cover = pages[..pages.len() - 1].join(" ");
    in_order(&cover, &["cerchietto doppio della tua taglia"]);
}

/// The two sizes on the same sheet.
fn nested(all: &[Skirt; 2], zips: &[&Zips], file: &str) -> Vec<String> {
    let pieces: Vec<Vec<PrintPiece<'_>>> = all.iter().map(Skirt::pieces).collect();
    let layers: Vec<Layer<'_>> = pieces
        .iter()
        .map(|p| Layer {
            pieces: p,
            shift: &[],
        })
        .collect();
    let mut sheet = Sheet::new();
    layout(
        &pieces[0],
        Paper::A0,
        &mut SheetWorkspace::new(),
        &mut sheet,
    )
    .expect("a layout");
    let pockets: Vec<&Pockets> = all.iter().map(|g| &g.pockets).collect();
    let sizes = NestedSizes {
        sizes: &[46, 44],
        hems: &[true; 2],
        openings: &[&[][..]; 2],
        zips,
        slits: &[&NO_ZIPS; 2],
        entries: &[None; 2],
        edging: &[&[][..]; 2],
        bands: &[&NO_BANDS; 2],
        facings: &[&NO_FACINGS; 2],
        pockets: &pockets,
        laps: &vec![&NO_LAPS; all.len()],
        flies: &vec![&NO_FLIES; all.len()],
        collars: &vec![&NO_COLLARS; all.len()],
        flounces: &vec![&NO_FLOUNCES; all.len()],
    };
    let mut bytes = Vec::new();
    let meta = all[0].meta(zips[0]);
    write_nested_pdf(&layers, &sizes, &all[0].seams, &sheet, &meta, &mut bytes).expect("a pdf");
    read(&bytes, file)
}
