//! The buttons on the centre front in the PDF (M8, `docs/plans/M8-bottoni.md`), on a bodice made
//! by hand: a front that goes on beyond its centre, a back on the fold, the facing of the neckline
//! of the back and that of the front, in one with that of the buttons.
//!
//! With `MOU_LAP_OUT` the prints are written there, to be looked at.

use glam::DVec2;
use mou_io::lang::Lang;
use mou_io::pdf::{
    Bands, EdgingKind, Facing, FacingEndNote, FacingPartNote, Facings, LapNote, LapRefusal, Laps,
    NestedSizes, Pockets, PrintMeta, Zips, write_nested_pdf, write_pdf,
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
static NO_POCKETS: Pockets = Pockets::NONE;
static NO_FLIES: mou_io::pdf::Flies = mou_io::pdf::Flies::NONE;
static NO_FLOUNCES: mou_io::pdf::Flounces = mou_io::pdf::Flounces::NONE;
static NO_COLLARS: mou_io::pdf::Collars = mou_io::pdf::Collars::NONE;

/// The lap, the margin of its edge, and how far the facing goes into the piece, mm.
const LAP: f64 = 15.0;
const MARGIN: f64 = 10.0;
const FACING_IN: f64 = 45.0;

type Centres = Vec<Option<PrintCentre>>;
type Item = (&'static str, PatternPiece, CutLine, Centres);

fn index(k: usize) -> u32 {
    u32::try_from(k).expect("a small piece")
}

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn bounds(all: &[DVec2]) -> [DVec2; 2] {
    let first = [all[0]; 2];
    all.iter().fold(first, |b, p| [b[0].min(*p), b[1].max(*p)])
}

/// The ring moved out by `margins` along its segments.
fn wide(ring: &[DVec2], margins: &[f64]) -> Vec<DVec2> {
    let count = ring.len();
    let area: f64 = (0..count)
        .map(|k| ring[k].perp_dot(ring[(k + 1) % count]))
        .sum();
    let line = |k: usize| {
        let (a, b) = (ring[k], ring[(k + 1) % count]);
        let dir = (b - a).normalize();
        (a + v(dir.y, -dir.x) * area.signum() * margins[k], dir)
    };
    let mut out: Vec<DVec2> = (0..count)
        .map(|k| {
            let ((from, u), (to, w)) = (line((k + count - 1) % count), line(k));
            let cross = u.perp_dot(w);
            if cross.abs() < 1e-3 {
                to
            } else {
                from + u * ((to - from).perp_dot(w) / cross)
            }
        })
        .collect();
    out.push(out[0]);
    out
}

/// A piece of these edges, each its points without the last, which is the first of the next.
fn piece(edges: &[Vec<DVec2>], label_at: DVec2, room: f64) -> PatternPiece {
    let mut points: Vec<DVec2> = edges.concat();
    points.push(points[0]);
    let mut from = 0;
    let mut out = Vec::new();
    for (arc, edge) in (0..).zip(edges) {
        let to = from + edge.len();
        let len_mm = points[from..=to].windows(2).map(|w| w[0].distance(w[1]));
        out.push(PatternEdge {
            arc,
            curve: arc,
            kind: RimKind::Free,
            line: index(from)..index(to + 1),
            len_mm: len_mm.sum(),
        });
        from = to;
    }
    PatternPiece {
        rim_at: (0..index(points.len())).collect(),
        edges: out,
        bbox: bounds(&points),
        grain: [label_at - v(0.0, 60.0), label_at + v(0.0, 60.0)],
        label_at,
        label_room_mm: room,
        points,
        ..PatternPiece::default()
    }
}

/// `cut`: the ring that is cut along, if it is not that of the piece, and its margins, one for each
/// point.
fn cut_line(piece: &PatternPiece, ring: &[DVec2], margins: &[f64]) -> CutLine {
    let points = wide(ring, margins);
    CutLine {
        bbox: bounds(&points),
        points,
        grain: piece.grain,
        darts: Vec::new(),
        fold: None,
    }
}

/// The neckline from the shoulder to the centre, `deep` below it.
fn neckline(r: f64, deep: f64) -> Vec<DVec2> {
    (0..12)
        .map(|k| {
            let t = f64::from(k) / 12.0 * std::f64::consts::FRAC_PI_2;
            v(r * t.cos(), deep * t.sin())
        })
        .collect()
}

fn mirror(points: &[DVec2]) -> Vec<DVec2> {
    points.iter().map(|p| v(-p.x, p.y)).collect()
}

struct Garment {
    items: Vec<Item>,
    facings: Facings,
    laps: Laps,
    seams: SeamTable,
}

/// The neckline: half its width, and how deep it is on the front and on the back, mm.
const NECK: f64 = 75.0;
const NECK_FRONT: f64 = 85.0;
const NECK_BACK: f64 = 25.0;

/// The edge of the lap, from above.
fn lap_edge(hem: f64) -> [DVec2; 2] {
    let neck = neckline(NECK, NECK_FRONT);
    let last = neck[neck.len() - 1];
    let top = last.lerp(v(0.0, NECK_FRONT), (last.x - LAP) / last.x);
    [v(-LAP, top.y), v(-LAP, hem)]
}

fn centre(kind: CentreKind, side: CentreSide) -> Centres {
    let mut out: Centres = vec![None; 5];
    out[1] = Some(PrintCentre { kind, side });
    out
}

/// The front, open at the centre; its cutting line goes round the lap.
fn front(hem: f64) -> Item {
    let neck = neckline(NECK, NECK_FRONT);
    let front = [
        neck.clone(),
        vec![v(0.0, NECK_FRONT)],
        vec![v(0.0, hem)],
        vec![v(250.0, hem), v(240.0, 190.0)],
        vec![v(190.0, 35.0)],
    ];
    let front_piece = piece(&front, v(140.0, 330.0), 90.0);
    // Round the lap: the last points of the neckline and the hem in the mirror.
    let mut ring = neck.clone();
    ring.push(v(0.0, NECK_FRONT));
    let mut margins = vec![MARGIN; ring.len()];
    ring.extend(lap_edge(hem));
    margins.extend([MARGIN, 20.0]);
    ring.extend([v(250.0, hem), v(240.0, 190.0), v(190.0, 35.0)]);
    margins.extend([MARGIN; 3]);
    let front_cut = cut_line(&front_piece, &ring, &margins);

    let open = centre(CentreKind::Open, CentreSide::Front);
    ("Davanti", front_piece, front_cut, open)
}

/// The back, on the fold.
fn back(hem: f64) -> Item {
    let mut back = neckline(NECK, NECK_BACK);
    back = mirror(&back);
    let back = [
        back,
        vec![v(0.0, NECK_BACK)],
        vec![v(0.0, hem)],
        vec![v(-250.0, hem), v(-240.0, 190.0)],
        vec![v(-190.0, 35.0)],
    ];
    let back_piece = piece(&back, v(-130.0, 330.0), 90.0);
    let ring = back.concat();
    let mut margins = vec![MARGIN; ring.len()];
    margins[12] = 0.0;
    margins[13] = 20.0;
    let mut back_cut = cut_line(&back_piece, &ring, &margins);
    back_cut.fold = Some([v(0.0, NECK_BACK - MARGIN), v(0.0, hem + 20.0)]);

    let fold = centre(CentreKind::Fold, CentreSide::Back);
    ("Dietro", back_piece, back_cut, fold)
}

/// The facing of the neckline of the back.
fn neck_facing() -> Item {
    let shoulder = v(NECK, 0.0) + (v(190.0, 35.0) - v(NECK, 0.0)).normalize() * 60.0;
    let outer = mirror(&neckline(NECK, NECK_BACK));
    let mut inner = mirror(&neckline(shoulder.x, NECK_BACK + 60.0));
    inner[0] = v(-shoulder.x, shoulder.y);
    inner.push(v(0.0, NECK_BACK + 60.0));
    inner.reverse();
    let part = [
        outer,
        vec![v(0.0, NECK_BACK)],
        inner[..12].to_vec(),
        vec![inner[12]],
    ];
    let own = piece(&part, v(-75.0, 62.0), 22.0);
    let ring = part.concat();
    let mut margins = vec![MARGIN; ring.len()];
    margins[12] = 0.0;
    for m in &mut margins[13..25] {
        *m = 0.0;
    }
    let mut cut = cut_line(&own, &ring, &margins);
    cut.fold = Some([v(0.0, NECK_BACK - MARGIN), v(0.0, NECK_BACK + 60.0)]);
    let mut fold: Centres = vec![None; 4];
    fold[1] = Some(PrintCentre {
        kind: CentreKind::Fold,
        side: CentreSide::Back,
    });
    ("Paramontura scollo \u{2013} Dietro", own, cut, fold)
}

/// The facing of the buttons: border, hem, inner edge, and the neckline; `faced`: with that of the
/// neckline, up to the shoulder.
fn lap_facing(hem: f64, faced: bool) -> Item {
    let edge = lap_edge(hem);
    let mut upper = neckline(NECK, NECK_FRONT);
    upper.push(v(0.0, NECK_FRONT));
    let mut part = vec![vec![edge[0]], vec![edge[1]]];
    if faced {
        let mut inner = vec![v(FACING_IN, hem), v(FACING_IN, NECK_FRONT + 50.0)];
        inner.extend([v(100.0, NECK_FRONT + 10.0)]);
        part.push(inner);
        let along = (v(190.0, 35.0) - v(NECK, 0.0)).normalize();
        part.push(vec![v(NECK, 0.0) + along * 60.0]);
        part.push(upper);
    } else {
        part.push(vec![v(FACING_IN, hem)]);
        let from = upper
            .iter()
            .position(|p| p.x < FACING_IN)
            .expect("a wide neckline");
        let (a, b) = (upper[from - 1], upper[from]);
        let mut top = vec![a.lerp(b, (a.x - FACING_IN) / (a.x - b.x))];
        top.extend_from_slice(&upper[from..]);
        part.push(top);
    }
    let own = piece(&part, v(15.0, 380.0), 30.0);
    let ring = part.concat();
    let mut margins = vec![MARGIN; ring.len()];
    margins[1] = 20.0;
    margins[2] = 0.0;
    if faced {
        margins[3] = 0.0;
        margins[4] = 0.0;
    }
    let cut = cut_line(&own, &ring, &margins);
    let none = vec![None; part.len()];
    ("Paramontura davanti \u{2013} Davanti", own, cut, none)
}

fn lap_note(hem: f64, count: u32, label: u32) -> LapNote {
    let step = (hem - 100.0 - (NECK_FRONT + 16.0)) / f64::from(count - 1);
    let at = |k: u32| NECK_FRONT + 16.0 + step * f64::from(k);
    LapNote {
        piece: 0,
        edge: 1,
        back: false,
        label,
        lap_mm: LAP,
        button_mm: 12.0,
        lap_edge: lap_edge(hem),
        holes: (0..count)
            .map(|k| [v(12.0, at(k)), v(-3.0, at(k))])
            .collect(),
        buttons: (0..count).map(|k| v(0.0, at(k))).collect(),
        caught: [None; 2],
        faced: [FacingEndNote::Sewn; 2],
        refused: None,
    }
}

fn neck_note() -> Facing {
    Facing {
        id: 7,
        label: 2,
        at: Some(EdgingKind::Neckline),
        width_mm: 60.0,
        ring_mm: 420.0,
        parts: vec![FacingPartNote {
            ends: [FacingEndNote::Sewn, FacingEndNote::Fold],
            darts_mm: vec![],
        }],
        sewn_edges: vec![(0, 0), (1, 0)],
        refused: None,
    }
}

fn seam_table(long: f64) -> SeamTable {
    let side = |piece, edge| SeamSide {
        piece,
        edge,
        reversed: false,
        twin: false,
    };
    let seam = |label: u32, edge: u32, len: f64| Seam {
        arc: label,
        curve: label,
        kind: SeamKind::Join,
        sides: [side(0, edge), side(1, edge)],
        label,
        len_mm: [len; 2],
        fullness: [1.0; 2],
        run: label,
    };
    let mut seams = SeamTable::default();
    seams.seams = vec![seam(0, 3, long - 100.0), seam(1, 4, 120.0)];
    seams.runs = (0..2)
        .map(|k| SeamRun {
            curve: k,
            seams: k..k + 1,
            len_mm: [330.0; 2],
            sewn_mm: [330.0; 2],
        })
        .collect();
    seams
}

/// A bodice `long` mm long with `count` buttons; `faced`: with a facing on its neckline.
fn garment(long: f64, count: u32, faced: bool) -> Garment {
    let hem = long + NECK_FRONT;
    let mut items = vec![front(hem), back(hem)];
    let mut facings = Facings::NONE;
    if faced {
        items.push(neck_facing());
        facings.facings.push(neck_note());
    }
    items.push(lap_facing(hem, faced));
    Garment {
        items,
        facings,
        laps: Laps {
            laps: vec![lap_note(hem, count, if faced { 3 } else { 2 })],
        },
        seams: seam_table(long),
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
                mirrored_pair: name.ends_with("Davanti"),
                centre,
                gather: &[],
            })
            .collect()
    }

    fn meta(&self) -> PrintMeta<'_> {
        PrintMeta {
            lang: Lang::It,
            title: "Camicetta",
            size_label: "Taglia 44",
            body: &[],
            hem: true,
            centres: &[],
            openings: &[],
            entry: None,
            edging: &[],
            zips: &NO_ZIPS,
            slits: &NO_ZIPS,
            bands: &NO_BANDS,
            facings: &self.facings,
            pockets: &NO_POCKETS,
            laps: &self.laps,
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

/// The words of every page; the print goes in `MOU_LAP_OUT` too.
fn read(bytes: &[u8], file: &str) -> Vec<String> {
    if let Some(out) = std::env::var_os("MOU_LAP_OUT") {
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
                let of = of.replace("\\226", "\u{2013}").replace("\\340", "à");
                said.push(of.replace("\\350", "è").replace("\\354", "ì"));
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

fn letters(page: &str, letter: &str) -> usize {
    page.split(' ').filter(|w| *w == letter).count()
}

#[test]
fn the_pieces_say_what_they_are() {
    let pages = garment(500.0, 6, true).print(Paper::A0, "mano_a0.pdf");
    let sheets = pages.last().expect("a sheet");
    for said in [
        "CENTRO DAVANTI",
        "bottoni",
        "sormonta 1,5 cm",
        "asole a destra di chi indossa, bottoni a sinistra",
        "Paramontura davanti Davanti",
        "+ 2 in tela adesiva",
        "cuci sulla linea dell'orlo",
        "unisci (cucitura B)",
    ] {
        assert!(sheets.contains(said), "{said:?} not in {sheets}");
    }
    assert!(!sheets.contains("aperto"), "{sheets}");
    // The neckline: two pieces, the facing of the back and the joined one; the buttons: the lap and
    // its facing.
    assert_eq!(letters(sheets, "C"), 4, "{sheets}");
    assert_eq!(letters(sheets, "D"), 2, "{sheets}");
}

#[test]
fn the_cover_tells_how_to_sew_it() {
    let pages = garment(500.0, 6, true).print(Paper::A4Tiled, "mano_a4.pdf");
    let cover = pages[..3].join(" ");
    in_order(
        &cover,
        &[
            "Paramontura davanti \u{2013} Davanti: tagliare 2",
            "+ 2 in tela adesiva",
            "cm di tela adesiva alta 90 cm",
            "Il capo si chiude al centro davanti con i bottoni",
            "6 bottoni da 12 mm",
            "Lettera D",
            "Quella D è in un pezzo solo con la paramontura C",
        ],
    );
    assert!(!cover.contains("resta aperto"), "{cover}");
    in_order(
        &cover,
        &[
            "Cuci B con B",
            "stira la tela adesiva",
            "Unisci i pezzi di ogni",
            "C con C (scollo) e D con D (bordo dei bottoni)",
            "fanno angolo",
            "sulla linea dell'orlo",
            "Rifila a 5 mm",
            "Rivolta le paramonture",
            "Fai l'orlo",
            "Fai le asole sul lato destro",
            "Cuci i bottoni sul lato sinistro",
        ],
    );
}

#[test]
fn without_a_facing_on_the_neckline_the_lap_has_its_own() {
    let g = garment(500.0, 6, false);
    let pages = g.print(Paper::A0, "mano_solo_bottoni.pdf");
    let sheets = pages.last().expect("a sheet");
    assert!(sheets.contains("cuci al bordo del capo"), "{sheets}");
    assert_eq!(letters(sheets, "C"), 2, "{sheets}");
    let cover = pages[..pages.len() - 1].join(" ");
    assert!(cover.contains("Prepara la paramontura"), "{cover}");
    assert!(!cover.contains("Unisci i pezzi di ogni"), "{cover}");
    assert!(cover.contains("In alto cuci la paramontura"), "{cover}");
}

#[test]
fn buttons_that_are_refused_say_why_and_have_no_step() {
    for (why, said) in [
        (LapRefusal::Short, "troppo corto"),
        (LapRefusal::Bent, "dritto"),
        (LapRefusal::Shape, "pince"),
        (LapRefusal::Closure, "cerniera o uno spacco"),
    ] {
        let mut g = garment(500.0, 6, false);
        g.items.truncate(2);
        let lap = &mut g.laps.laps[0];
        lap.refused = Some(why);
        lap.holes.clear();
        lap.buttons.clear();
        let pages = g.print(Paper::A0, "mano_rifiuto.pdf");
        let cover = pages[..pages.len() - 1].join(" ");
        assert!(cover.contains("mancano i bottoni"), "{cover}");
        assert!(cover.contains(said), "{said}: {cover}");
        assert!(cover.contains("resta aperto"), "{cover}");
        assert!(!cover.contains("Fai le asole"), "{cover}");
        let sheets = pages.last().expect("a sheet");
        assert!(sheets.contains("aperto") && !sheets.contains("sormonta"));
    }
}

fn nested(all: &[Garment], sizes: &[u32], file: &str) -> Vec<String> {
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
    let n = all.len();
    let facings: Vec<&Facings> = all.iter().map(|g| &g.facings).collect();
    let laps: Vec<&Laps> = all.iter().map(|g| &g.laps).collect();
    let of = NestedSizes {
        sizes,
        hems: &vec![true; n],
        openings: &vec![&[][..]; n],
        zips: &vec![&NO_ZIPS; n],
        slits: &vec![&NO_ZIPS; n],
        entries: &vec![None; n],
        edging: &vec![&[][..]; n],
        bands: &vec![&NO_BANDS; n],
        facings: &facings,
        pockets: &vec![&NO_POCKETS; n],
        laps: &laps,
        flies: &vec![&NO_FLIES; n],
        collars: &vec![&NO_COLLARS; n],
        flounces: &vec![&NO_FLOUNCES; n],
    };
    let mut bytes = Vec::new();
    let meta = all[0].meta();
    write_nested_pdf(&layers, &of, &all[0].seams, &sheet, &meta, &mut bytes).expect("a pdf");
    // One size short of laps is no print.
    let short = NestedSizes {
        laps: &laps[..n - 1],
        ..of
    };
    let mut none = Vec::new();
    assert!(write_nested_pdf(&layers, &short, &all[0].seams, &sheet, &meta, &mut none).is_err());
    read(&bytes, file)
}

#[test]
fn the_buttons_are_said_by_groups_of_sizes() {
    let all = [
        garment(560.0, 7, true),
        garment(500.0, 6, true),
        garment(500.0, 6, true),
    ];
    let pages = nested(&all, &[54, 46, 44], "mano_taglie.pdf");
    let cover = pages[..pages.len() - 1].join(" ");
    in_order(
        &cover,
        &[
            "Taglie 44 e 46: ti servono 6 bottoni",
            "Taglia 54: ti servono 7 bottoni",
            "disegnati per la taglia 54",
            "con le misure scritte qui sopra",
            "alle altezze della tua taglia",
        ],
    );
}

#[test]
fn a_garment_without_buttons_prints_as_it_did() {
    let mut g = garment(500.0, 6, false);
    g.items.truncate(2);
    g.laps = Laps::NONE;
    let pages = g.print(Paper::A0, "mano_senza.pdf").join(" ");
    assert!(
        !pages.contains("botton") && !pages.contains("asol"),
        "{pages}"
    );
}
