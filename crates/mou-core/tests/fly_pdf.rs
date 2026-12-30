//! The fly of the trousers on the PDF of the pattern (M8, `docs/plans/M8-patta.md`, T4), read from
//! the file: the words of its two pieces, the topstitching on the front, what to buy and the steps
//! on the cover, at one size and nested.
//!
//! The scene does not make the flies yet (T3): here the pieces are those of `mou_pattern::fly` on
//! the front of the reference trousers, put by hand between the pieces of the garment and those of
//! the waistband. [`the_app_prints_the_fly`] is the test to run when it does.
//!
//! With `MOU_FLY_OUT=<dir>` the PDFs to look at are written there (`out/prove/M8/patta/`).

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use glam::DVec2;
use mou_core::scene::PatternScene;
use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, CurveId, EdgeKey, Edit, Engine, GestureId, Mode,
    Paper,
};
use mou_io::lang::Lang;
use mou_io::pdf::{
    Band, BandMeets, BandPart, Bands, Facings, Flies, FlyNote, FlyRefusal, Laps, NestedSizes,
    Pockets, PrintMeta, Zip, ZipEdge, ZipPlace, ZipStop, ZipTouch, Zips, write_nested_pdf,
    write_pdf,
};
use mou_pattern::allowance::{AllowanceWorkspace, Allowances, CutLine, cut_line};
use mou_pattern::fly::{
    FLY_FREE_EDGE, FlyInput, FlyWorkspace, fly_facing, fly_shield, fly_stitch, waist_edge,
};
use mou_pattern::outline::PatternPiece;
use mou_pattern::seams::letters;
use mou_pattern::sheet::{
    Layer, Paper as SheetPaper, PrintPiece, Sheet, SheetWorkspace, layout, layout_layers,
};
use pdf_read::Pdf;

static NO_FLOUNCES: mou_io::pdf::Flounces = mou_io::pdf::Flounces::NONE;
static NO_COLLARS: mou_io::pdf::Collars = mou_io::pdf::Collars::NONE;

const FRONT: CurveId = CurveId::CENTRE_FRONT;
const WAIST: CurveId = CurveId(0);
const OPEN_MM: f64 = 160.0;

static NO_ZIPS: Zips = Zips::NONE;
static NO_FACINGS: Facings = Facings::NONE;
static NO_POCKETS: Pockets = Pockets::NONE;
static NO_LAPS: Laps = Laps::NONE;

/// The reference trousers with a zip of 16 cm at the centre front, and a waistband if `band`.
fn trousers(size: u32, kind: ClosureKind, band: bool) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/pantaloni/project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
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
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    let mut edits = vec![Edit::SetClosure {
        curve: FRONT,
        closure: Some(Closure {
            from: ClosureFrom::Start,
            mm: Some(OPEN_MM),
            kind,
        }),
    }];
    edits.extend(band.then_some(Edit::SetBand {
        curve: WAIST,
        mm: Some(40.0),
    }));
    for edit in edits {
        engine.submit(Command::Edit {
            edit,
            gesture: None,
        });
        assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    }
    engine
}

/// The trousers with a fly made by hand, and what the print needs of them.
struct Made {
    engine: Engine,
    names: Vec<String>,
    /// The facing and the shield.
    cut: Vec<(PatternPiece, CutLine)>,
    zips: Zips,
    bands: Bands,
    flies: Flies,
    /// The upper end of the centre, which the sizes are nested at.
    top: DVec2,
}

fn cut(piece: &PatternPiece, margins: &[f64]) -> CutLine {
    let mut out = CutLine::new();
    let widths = Allowances {
        widths: margins,
        centre_x: f64::NAN,
        centre: &[],
    };
    cut_line(piece, widths, &mut AllowanceWorkspace::new(), &mut out).expect("a cutting line");
    out
}

/// The zip as `scene::zips` gives it to the print.
fn zips(scene: &PatternScene) -> Zips {
    let set = scene.closures();
    let mut out = Zips {
        zips: vec![Zip {
            id: FRONT.0,
            place: ZipPlace::CentreFront,
            cm: 16,
            short: false,
            asked_cm: Some(16),
            upright: true,
            stops: [false, true],
        }],
        ..Zips::NONE
    };
    for e in &set.edges {
        let Some(open_mm) = e.open_mm else { continue };
        out.edges.push(ZipEdge {
            zip: 0,
            seam: e.seam,
            piece: e.piece,
            edge: e.edge,
            open_mm,
            margin_mm: e.margin_mm,
            whole: false,
        });
        out.touches.push(ZipTouch {
            zip: 0,
            seam: e.seam,
        });
    }
    for m in set.marks.iter().filter(|m| m.stop) {
        out.stops.push(ZipStop {
            zip: 0,
            seam: out.edges[0].seam,
            piece: m.piece,
            at: m.at,
            lower: true,
        });
    }
    out
}

/// The waistband as `scene::bands` gives it to the print, without its notches.
fn bands(scene: &PatternScene) -> Bands {
    let set = scene.bands();
    let mut out = Bands::NONE;
    for band in set.bands() {
        assert_eq!(band.problem, None);
        let parts = set.parts().iter().map(|p| BandPart {
            fold: p.fold,
            notches: Vec::new(),
        });
        out.bands.push(Band {
            id: band.curve.0,
            label: band.label,
            height_mm: band.height_mm,
            ring_mm: band.piece.ring_mm,
            overlap_mm: band.piece.overlap_mm,
            lap_mm: 0.0,
            opens: Some(BandMeets::CentreFront),
            others: false,
            margins_mm: band.margins_mm,
            better_shaped: false,
            across: true,
            parts: parts.collect(),
            edges: band.sewn_edges().collect(),
            cuff: None,
        });
    }
    out
}

fn made(size: u32, band: bool) -> Made {
    let engine = trousers(size, ClosureKind::Zip, band);
    let scene = &engine.scene().pattern;
    let ids: Vec<_> = scene.seam_pieces().collect();
    let (zips, bands) = (zips(scene), bands(scene));
    let on = zips.edges[0];
    let outline = scene.opened(ids[on.piece as usize]).expect("a front");
    let line = outline.edge_points(on.edge as usize);
    let (first, last) = (line[0], line[line.len() - 1]);
    let top_first = first.y < last.y;
    // The left half of the wearer is drawn: its copy lies over.
    let input = FlyInput {
        outline,
        edge: on.edge,
        open_mm: [0.0, OPEN_MM],
        top_first,
        over_is_copy: true,
    };
    let mut facing = PatternPiece::default();
    fly_facing(&input, &mut FlyWorkspace::new(), &mut facing).expect("a facing");
    let mut stitch = Vec::new();
    fly_stitch(&input, &mut stitch);
    let mut shield = PatternPiece::default();
    fly_shield(OPEN_MM, &mut shield);
    let mut margins = [15.0; 4];
    margins[waist_edge(top_first, true) as usize] = 10.0;
    margins[FLY_FREE_EDGE as usize] = 0.0;
    let cuts = [cut(&facing, &margins), cut(&shield, &[10.0; 4])];
    let seams = scene.seams().seams.iter().map(|s| s.label);
    let last_label = seams.chain(bands.bands.iter().map(|b| b.label)).max();
    let flies = Flies {
        flies: vec![FlyNote {
            id: FRONT.0,
            label: last_label.expect("a seam") + 1,
            piece: on.piece,
            edge: on.edge,
            margin_mm: 15.0,
            stitch,
            refused: None,
        }],
    };
    let names = ids.iter().map(|&id| {
        let named = scene.outline(id).is_some();
        assert!(named);
        if id == ids[on.piece as usize] {
            "Davanti".to_owned()
        } else {
            "Dietro".to_owned()
        }
    });
    Made {
        names: names.collect(),
        cut: [facing, shield].into_iter().zip(cuts).collect(),
        top: if top_first { first } else { last },
        zips,
        bands,
        flies,
        engine,
    }
}

impl Made {
    fn pieces(&self) -> Vec<PrintPiece<'_>> {
        let scene = &self.engine.scene().pattern;
        let plain = |piece, cut_line, name| PrintPiece {
            piece,
            cut_line,
            notches: &[],
            name,
            mirrored_pair: false,
            centre: &[],
            gather: &[],
        };
        let own = scene.seam_pieces().zip(&self.names).map(|(id, name)| {
            let (piece, cut) = (scene.opened(id), scene.cut_line(id));
            PrintPiece {
                notches: scene.notches(id).expect("notches"),
                mirrored_pair: true,
                ..plain(piece.expect("a piece"), cut.expect("a cut"), name)
            }
        });
        let mut out: Vec<PrintPiece<'_>> = own.collect();
        if self.flies.flies[0].refused.is_none() {
            let names = ["Finta", "Controfinta"];
            let cut = self.cut.iter().zip(names);
            out.extend(cut.map(|((piece, cut), name)| plain(piece, cut, name)));
        }
        out.extend(scene.bands().parts().iter().map(|p| p.print()));
        out
    }

    fn meta<'a>(&'a self, size_label: &'a str) -> PrintMeta<'a> {
        PrintMeta {
            lang: Lang::It,
            title: "Pantaloni con la patta",
            size_label,
            body: &[],
            hem: true,
            centres: &[],
            openings: &[],
            entry: None,
            edging: &[],
            zips: &self.zips,
            slits: &NO_ZIPS,
            bands: &self.bands,
            facings: &NO_FACINGS,
            pockets: &NO_POCKETS,
            laps: &NO_LAPS,
            flies: &self.flies,
            collars: &NO_COLLARS,
            flounces: &NO_FLOUNCES,
        }
    }

    fn print(&self, paper: SheetPaper, file: &str) -> Pdf {
        let pieces = self.pieces();
        let mut sheet = Sheet::new();
        layout(&pieces, paper, &mut SheetWorkspace::new(), &mut sheet).expect("a layout");
        let mut out = Vec::new();
        let seams = self.engine.scene().pattern.seams();
        write_pdf(&pieces, seams, &sheet, &self.meta("Taglia 44"), &mut out).expect("a pdf");
        read(&out, file)
    }
}

fn nested(all: &[Made], sizes: &[u32], file: &str) -> Pdf {
    let pieces: Vec<Vec<PrintPiece<'_>>> = all.iter().map(Made::pieces).collect();
    let shifts: Vec<Vec<DVec2>> = (all.iter().zip(&pieces))
        .map(|(m, of)| {
            let front = m.flies.flies[0].piece as usize;
            let shift = |i| {
                if i == front {
                    all[0].top - m.top
                } else {
                    DVec2::ZERO
                }
            };
            (0..of.len()).map(shift).collect()
        })
        .collect();
    let layers: Vec<Layer<'_>> = (pieces.iter().zip(&shifts))
        .map(|(pieces, shift)| Layer { pieces, shift })
        .collect();
    let mut sheet = Sheet::new();
    let ws = &mut SheetWorkspace::new();
    layout_layers(&layers, SheetPaper::A0, ws, &mut sheet).expect("a layout");
    let n = all.len();
    let of = |pick: fn(&Made) -> &Zips| -> Vec<&Zips> { all.iter().map(pick).collect() };
    let bands: Vec<&Bands> = all.iter().map(|m| &m.bands).collect();
    let flies: Vec<&Flies> = all.iter().map(|m| &m.flies).collect();
    let nest = NestedSizes {
        sizes,
        hems: &vec![true; n],
        openings: &vec![&[][..]; n],
        zips: &of(|m| &m.zips),
        slits: &vec![&NO_ZIPS; n],
        entries: &vec![None; n],
        edging: &vec![&[][..]; n],
        bands: &bands,
        facings: &vec![&NO_FACINGS; n],
        pockets: &vec![&NO_POCKETS; n],
        laps: &vec![&NO_LAPS; n],
        flies: &flies,
        collars: &vec![&NO_COLLARS; n],
        flounces: &vec![&NO_FLOUNCES; n],
    };
    let mut out = Vec::new();
    let seams = all[0].engine.scene().pattern.seams();
    let meta = all[0].meta("Taglie");
    write_nested_pdf(&layers, &nest, seams, &sheet, &meta, &mut out).expect("a pdf");
    read(&out, file)
}

fn read(pdf: &[u8], file: &str) -> Pdf {
    if let Some(dir) = std::env::var_os("MOU_FLY_OUT") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("a directory");
        std::fs::write(dir.join(file), pdf).expect("written");
    }
    pdf_read::read(pdf)
}

/// The words of the cover, and those of the sheets.
fn said(pdf: &Pdf) -> [String; 2] {
    let sheet = |t: &String| t.contains(" \u{B7} foglio ");
    let first = pdf.pages.iter().position(|p| p.texts.iter().any(sheet));
    let (cover, sheets) = pdf.pages.split_at(first.expect("a sheet"));
    [cover, sheets].map(|of| {
        let all: Vec<String> = of.iter().flat_map(|p| p.texts.clone()).collect();
        all.join(" ")
    })
}

fn in_order(said: &str, what: &[&str]) {
    let mut from = 0;
    for w in what {
        let at = said[from..].find(w);
        from += at.unwrap_or_else(|| panic!("no \"{w}\" after {from} in: {said}")) + w.len();
    }
}

/// The seven steps, by their first words.
const STEPS: [&str; 7] = [
    "Prepara la finta:",
    "Prepara la controfinta:",
    "solo sul davanti destro: appoggia la finta",
    "Apri la finta in fuori",
    "Sul davanti sinistro piega verso il rovescio 1 cm",
    "Appoggia il davanti destro sul sinistro, centro su centro",
    "fai la travetta",
];

/// How many lines there are with the dashes of the topstitching.
fn stitched(pdf: &Pdf) -> usize {
    let paths = pdf.pages.iter().flat_map(|p| &p.paths);
    let is = |d: &[f64]| matches!(d, [a, b] if (a - 1.0).abs() < 0.01 && (b - 1.4).abs() < 0.01);
    paths.filter(|p| is(&p.dash_mm)).count()
}

#[test]
fn the_fly_is_on_the_pieces_and_on_the_cover() {
    let made = made(44, true);
    let letter = letters(made.flies.flies[0].label).to_string();
    for (paper, file) in [
        (SheetPaper::A0, "patta-44-a0.pdf"),
        (SheetPaper::A4Tiled, "patta-44-a4.pdf"),
    ] {
        let pdf = made.print(paper, file);
        let [cover, sheets] = said(&pdf);
        for word in [
            "Finta",
            "Controfinta",
            "+ 1 in tela adesiva",
            "carta a faccia in su",
            "cuci a 1,5 cm dal bordo",
            "zigzag",
            "piega",
            "vita",
            "impuntura: solo sul davanti destro",
            "cerniera, 16 cm",
        ] {
            assert!(sheets.contains(word), "{file}: no \"{word}\" in {sheets}");
        }
        assert!(stitched(&pdf) > 0, "{file}: no topstitching");
        in_order(
            &cover,
            &[
                "Finta: tagliare 1 + 1 in tela adesiva",
                "Controfinta: tagliare 1",
                "cerniera da 16 cm e 1 bottone da 15 mm",
                "carta a faccia in su e colla in su",
            ],
        );
        in_order(&cover, &["fino al cerchietto; sopra resta aperto"]);
        in_order(&cover, &STEPS);
        in_order(
            &cover,
            &[STEPS[6], "Prepara il cinturino", "asola di 18 mm"],
        );
        assert!(cover.contains(&format!(
            "Cuci {letter} con {letter}, solo sul davanti destro"
        )));
        assert!(!cover.contains("Metti la cerniera"), "{cover}");
        assert!(!cover.contains("oppure un gancio"), "{cover}");
    }
}

/// The letter of the facing is on the front and on the facing, and no other piece.
#[test]
fn the_facing_and_the_front_have_the_same_letter() {
    let made = made(44, true);
    let letter = letters(made.flies.flies[0].label).to_string();
    let pdf = made.print(SheetPaper::A0, "patta-44-a0.pdf");
    let last = pdf.pages.last().expect("a sheet");
    assert_eq!(last.texts.iter().filter(|t| **t == letter).count(), 2);
}

#[test]
fn without_a_waistband_a_hook_closes_the_waist() {
    let [cover, _] = said(&made(44, false).print(SheetPaper::A0, "patta-gancetto-a0.pdf"));
    in_order(
        &cover,
        &["cerniera da 16 cm e 1 gancetto", "cuci il gancetto in alto"],
    );
    in_order(&cover, &STEPS);
    assert!(!cover.contains("bottone"), "{cover}");
}

/// A refused fly leaves the print of the zip alone, with the reason.
#[test]
fn a_refused_fly_says_why_and_leaves_the_zip() {
    let mut made = made(44, true);
    made.flies.flies[0].refused = Some(FlyRefusal::Curved);
    let pdf = made.print(SheetPaper::A0, "patta-rifiutata-a0.pdf");
    let [cover, sheets] = said(&pdf);
    in_order(&cover, &["manca la patta che hai chiesto", "curva troppo"]);
    in_order(&cover, &["Metti la cerniera di 16 cm"]);
    assert!(!cover.contains("Finta"), "{cover}");
    assert!(!sheets.contains("impuntura"), "{sheets}");
    assert_eq!(stitched(&pdf), 0);
}

/// Nested, the size whose stop is higher is told so.
#[test]
fn a_size_with_a_higher_stop_has_its_words() {
    let mut all = [54, 46, 38].map(|size| made(size, true));
    let [cover, sheets] = said(&nested(&all, &[54, 46, 38], "patta-taglie-a0.pdf"));
    in_order(
        &cover,
        &[
            "cerniera da 16 cm e 1 bottone",
            "disegnata per la taglia 54",
            "dritta dalla vita fino a 2 cm sopra il cerchietto",
        ],
    );
    in_order(&cover, &STEPS);
    assert!(!cover.contains("la finta avanza"), "{cover}");
    assert!(sheets.contains("impuntura (taglia 54)"), "{sheets}");
    let zip = &mut all[0].zips.zips[0];
    (zip.cm, zip.short) = (15, true);
    let [cover, _] = said(&nested(&all, &[54, 46, 38], "patta-taglie-corta-a0.pdf"));
    in_order(
        &cover,
        &["Alla taglia 54 il cerchietto \u{E8} pi\u{F9} in alto e la finta avanza"],
    );
    in_order(&cover, &["15 cm per la 54"]);
}

/// The margin the user chose is in the words: what the facing is sewn at, and the fold of the left
/// front, which leaves 5 mm past the centre. One too narrow gives way.
#[test]
fn the_words_follow_the_margin_of_the_centre() {
    for (mm, sewn, fold) in [(10.0, "1,5 cm", "1 cm"), (20.0, "2 cm", "1,5 cm")] {
        let mut engine = trousers(44, ClosureKind::Fly, true);
        let piece = engine.scene().pattern.view().flies[0].piece;
        let (edge, mm) = (
            EdgeKey {
                piece,
                curve: FRONT,
            },
            Some(mm),
        );
        engine.submit(Command::Edit {
            edit: Edit::SetEdgeAllowance { edge, mm },
            gesture: None,
        });
        assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
        engine.submit(Command::ExportPdf {
            paper: Paper::A0,
            title: None,
            sizes: Box::default(),
        });
        engine.process();
        let [cover, sheets] = said(&pdf_read::read(&engine.take_export()));
        let sews = format!("cuci a {sewn} dal bordo");
        assert!(sheets.contains(&sews), "{sheets}");
        let words = [
            format!("Cuci a {sewn} dal bordo, dalla vita"),
            format!("piega verso il rovescio {fold} del margine"),
            "sporge 5 mm oltre il centro".to_owned(),
            format!("taglietto di {fold} solo in quel margine"),
            "a filo del bordo tagliato".to_owned(),
        ];
        in_order(&cover, &words.each_ref().map(String::as_str));
    }
}

/// The whole road, from the document to the file.
#[test]
fn the_app_prints_the_fly() {
    let mut engine = trousers(44, ClosureKind::Fly, true);
    for (sizes, file) in [
        (vec![], "app-44-a0.pdf"),
        (vec![38, 44, 54], "app-taglie-a0.pdf"),
    ] {
        engine.submit(Command::ExportPdf {
            paper: Paper::A0,
            title: None,
            sizes: Box::new(sizes),
        });
        engine.process();
        let [cover, sheets] = said(&read(&engine.take_export(), file));
        in_order(&cover, &["cerniera da 16 cm e 1 bottone da 15 mm"]);
        in_order(&cover, &STEPS);
        in_order(&cover, &["4,5 cm"]);
        assert!(sheets.contains("carta a faccia in su"), "{sheets}");
        assert!(sheets.contains("solo sul davanti destro"), "{sheets}");
    }
}
