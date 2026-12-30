//! The reference garments as PDF (M2-T29): skirt (hem lengthened to 400 mm, margins 10 on
//! the seams and 30 on the hem) and bodice of `tests/golden/` at size 44, on A4 tiles and
//! on A0, as the print would write them, notches included.
//!
//! Checks the pages and the size of each (the cover and one page per sheet), and writes the
//! files to `target/pdf/` to look at and, if you like, to print.

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use make_golden::{GOLDEN_SIZE, Garment, golden_dir, replay};
use mou_core::pieces::{Copies, EdgeKey};
use mou_core::{Command, CurveId, Document, Edit, Engine, GestureId, Mode, UiUpdate};
use mou_io::lang::Lang;
use mou_io::pdf::{Bands, Facings, PrintMeta, Zips, write_pdf};
use mou_pattern::allowance::{CutLine, NotchMark, notch_marks};
use mou_pattern::outline::PatternPiece;
use mou_pattern::piece::RimKind;
use mou_pattern::seams::SeamTable;
use mou_pattern::sheet::{Paper, PrintPiece, Sheet, SheetWorkspace, layout};

const DROP_MM: f64 = 400.0;
const HEM_MM: f64 = 30.0;

fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
}

/// The garment on the body of size 44, in the pattern mode; the skirt hemmed.
fn garment(garment: Garment) -> Engine {
    let path = golden_dir().join(garment.dir()).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let doc: Document = serde_json::from_str(&text).expect("a document");
    let mut engine = Engine::new();
    replay(&mut engine, &doc);
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine.mark_all_dirty();
    engine.process();
    let json = engine
        .write_update_json()
        .expect("a full update")
        .to_owned();
    let update: UiUpdate = serde_json::from_str(&json).expect("an update");
    let pieces = update.pattern.expect("the pattern section").pieces;
    let mut gesture = 7100;
    let mut edit = |engine: &mut Engine, edit: Edit| {
        gesture += 1;
        let gesture = GestureId(gesture);
        engine.submit(Command::Edit {
            edit,
            gesture: Some(gesture),
        });
        engine.submit(Command::EndGesture { gesture });
    };
    if garment == Garment::Skirt {
        // Margins: 10 on the seams (the default), 30 on the hem; the hem lengthened.
        let mut hem = None;
        for p in &pieces {
            for e in p.edges.iter().filter(|e| e.hem) {
                hem = Some(e.curve);
                edit(
                    &mut engine,
                    Edit::SetEdgeAllowance {
                        edge: EdgeKey {
                            piece: p.id,
                            curve: e.curve,
                        },
                        mm: Some(HEM_MM),
                    },
                );
            }
        }
        edit(
            &mut engine,
            Edit::SetCurveDrop {
                curve: hem.expect("a hem"),
                mm: DROP_MM,
            },
        );
    }
    settle(&mut engine);
    engine
}

struct Part {
    name: String,
    piece: PatternPiece,
    cut: CutLine,
    marks: Vec<NotchMark>,
    mirrored: bool,
}

/// The pieces in the order of the seam table, with the notches as they are drawn.
fn parts(engine: &Engine) -> Vec<Part> {
    let scene = &engine.scene().pattern;
    let doc = engine.document();
    scene
        .seam_pieces()
        .enumerate()
        .map(|(k, id)| {
            let piece = scene.hemmed(id).expect("the outline").clone();
            let cut = scene.cut_line(id).expect("the cut line").clone();
            let widths: Vec<f64> = piece
                .edges
                .iter()
                .map(|e| match e.kind {
                    RimKind::Dart => 0.0,
                    _ => doc.edges.allowance(EdgeKey {
                        piece: id,
                        curve: CurveId(e.curve),
                    }),
                })
                .collect();
            let mut marks = Vec::new();
            notch_marks(
                &piece,
                &widths,
                &cut,
                scene.seams().notches_of(k),
                &mut marks,
            );
            let name = doc
                .pieces
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.name.to_owned())
                .expect("a piece of the document");
            Part {
                name,
                piece,
                cut,
                marks,
                mirrored: doc.mirrored.copies(id) == Copies::MirroredPair,
            }
        })
        .collect()
}

fn print_pieces(parts: &[Part]) -> Vec<PrintPiece<'_>> {
    parts
        .iter()
        .map(|p| PrintPiece {
            piece: &p.piece,
            cut_line: &p.cut,
            notches: &p.marks,
            name: &p.name,
            mirrored_pair: p.mirrored,
            centre: &[],
            gather: &[],
        })
        .collect()
}

/// Number of pages and the `MediaBox` of the last, a sheet (the cover is always A4), read from the bytes.
fn pages(bytes: &[u8]) -> (usize, Vec<f64>) {
    let text = String::from_utf8_lossy(bytes);
    let count = text.matches("/Type /Page\n").count() + text.matches("/Type /Page ").count();
    let at = text.rfind("/MediaBox").expect("a media box");
    let numbers: Vec<f64> = text[at..]
        .split(['[', ']'])
        .nth(1)
        .expect("the box")
        .split_whitespace()
        .map(|n| n.parse().expect("a number"))
        .collect();
    (count, numbers)
}

fn dir() -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pdf");
    std::fs::create_dir_all(&dir).expect("a directory for the files");
    dir
}

#[test]
fn the_reference_garments_make_pdfs() {
    let dir = dir();
    let mut ws = SheetWorkspace::new();
    for g in Garment::ALL {
        let engine = garment(g);
        let parts = parts(&engine);
        assert!(parts.len() >= 2);
        let pieces = print_pieces(&parts);
        let seams: &SeamTable = engine.scene().pattern.seams();
        assert!(!seams.seams.is_empty(), "{g:?}: seams");
        for (paper, tag, size) in [
            (Paper::A4Tiled, "a4", (595.276, 841.89)),
            (Paper::A0, "a0", (2383.937, 3370.394)),
        ] {
            let mut sheet = Sheet::new();
            layout(&pieces, paper, &mut ws, &mut sheet).expect("the garment fits");
            let meta = PrintMeta {
                lang: Lang::It,
                title: match g {
                    Garment::Skirt => "Gonna",
                    Garment::Bodice => "Corpetto",
                },
                size_label: &format!("Taglia {GOLDEN_SIZE}"),
                body: &[],
                hem: false,
                centres: &[],
                openings: &[],
                entry: None,
                edging: &[],
                zips: &Zips::NONE,
                slits: &Zips::NONE,
                bands: &Bands::NONE,
                facings: &Facings::NONE,
                pockets: &mou_io::pdf::Pockets::NONE,
                laps: &mou_io::pdf::Laps::NONE,
                flies: &mou_io::pdf::Flies::NONE,
                collars: &mou_io::pdf::Collars::NONE,
                flounces: &mou_io::pdf::Flounces::NONE,
            };
            let mut bytes = Vec::new();
            write_pdf(&pieces, seams, &sheet, &meta, &mut bytes).expect("a pdf");
            let what = format!("{g:?} {tag}");
            assert!(bytes.starts_with(b"%PDF-"), "{what}");
            assert!(bytes.trim_ascii_end().ends_with(b"%%EOF"), "{what}");
            let (count, media) = pages(&bytes);
            // A second page of the cover where the order of sewing does not fit on the first.
            let covers = count - sheet.pages.len();
            assert!((1..=2).contains(&covers), "{what}: {covers} pages of cover");
            assert!((media[2] - size.0).abs() < 0.01, "{what}: {media:?}");
            assert!((media[3] - size.1).abs() < 0.01, "{what}: {media:?}");
            let mut again = Vec::new();
            write_pdf(&pieces, seams, &sheet, &meta, &mut again).expect("a pdf");
            assert_eq!(bytes, again, "{what}: same bytes");
            println!("pdf {what}: {} pages, {} bytes", count, bytes.len());
            std::fs::write(dir.join(format!("{}-{tag}.pdf", g.dir())), &bytes)
                .expect("a file to look at");
        }
    }
}

// ---------------------------------------------------------------------------------------
// The bodice on the fold at the front, open at the back (M3-T18)
// ---------------------------------------------------------------------------------------

use glam::DVec3;
use mou_pattern::allowance::{AllowanceWorkspace, Allowances, cut_line};
use mou_pattern::flatten::{FlatShape, FlattenJob};
use mou_pattern::hem::{free_edges, hem_edges};
use mou_pattern::outline::{CentreKind, OutlineWorkspace, fold_line, outline};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, extract};
use mou_pattern::seams::{SeamInput, seams};
use mou_pattern::sheet::{CentreSide, PrintCentre};

/// A piece with the edge along the centre of the body said to be `kind`.
struct Half {
    name: String,
    id: u32,
    region: u32,
    mesh: PieceMesh,
    kinds: Vec<Option<CentreKind>>,
    side: CentreSide,
    outline: PatternPiece,
}

/// The pieces of the bodice: the front flattened with its centre kept straight, on the fold,
/// the back open. Nothing here is a number of the pattern.
fn halves(engine: &Engine) -> Vec<Half> {
    let scene = engine.scene();
    let cut = scene.pieces.mesh().expect("the cut of the current lines");
    let body = &scene.body;
    let mut ws = PieceWorkspace::new();
    let mut job = FlattenJob::new();
    let mut outline_ws = OutlineWorkspace::new();
    engine
        .document()
        .pieces
        .iter()
        .map(|piece| {
            let front = piece.name == "Davanti";
            let seed = body.surface_point(piece.seed).expect("a seed on the body");
            let region = cut.region_at(seed).expect("a region under the seed");
            let mut mesh = PieceMesh::new();
            assert_eq!(extract(cut, region, &mut ws, &mut mesh), Ok(()));
            let mut pos: Vec<DVec3> = Vec::new();
            mesh.positions(body.topology(), body.positions(), &mut pos);
            let centre: Vec<u32> = (0..mesh.rim_arcs.len())
                .filter(|&arc| {
                    mesh.arc_vertices(arc)
                        .all(|v| pos[v as usize].x.abs() < 1.0)
                })
                .map(|arc| u32::try_from(arc).expect("an arc"))
                .collect();
            assert_eq!(centre.len(), 1, "{}: one edge on the centre", piece.name);
            let shape = FlatShape {
                straight: if front { &centre } else { &[] },
            };
            assert_eq!(job.start_shaped(&mesh, &pos, None, shape), Ok(()));
            assert!(job.advance(u32::MAX));
            let mut printed = PatternPiece::new();
            outline(&mesh, job.flat(), &mut outline_ws, &mut printed);
            assert!(!printed.is_empty(), "{}", piece.name);
            let kind = if front {
                CentreKind::Fold
            } else {
                CentreKind::Open
            };
            let kinds = (0..mesh.rim_arcs.len())
                .map(|e| {
                    centre
                        .contains(&u32::try_from(e).expect("an arc"))
                        .then_some(kind)
                })
                .collect();
            Half {
                name: piece.name.to_owned(),
                id: piece.id.0,
                region,
                mesh,
                kinds,
                side: if front {
                    CentreSide::Front
                } else {
                    CentreSide::Back
                },
                outline: printed,
            }
        })
        .collect()
}

#[test]
#[allow(clippy::too_many_lines)]
fn the_bodice_front_on_the_fold_and_the_back_open_make_a_pdf() {
    let engine = garment(Garment::Bodice);
    let halves = halves(&engine);
    assert_eq!(halves.len(), 2);
    let inputs: Vec<SeamInput<'_>> = halves
        .iter()
        .map(|h| SeamInput {
            id: h.id,
            region: h.region,
            mesh: &h.mesh,
            outline: &h.outline,
            base: &h.outline,
            centre: &h.kinds,
            fullness: &[],
        })
        .collect();
    let mut table = SeamTable::new();
    seams(&inputs, &mut table);
    let regions: Vec<u32> = halves.iter().map(|h| h.region).collect();

    // The cutting line of each: 10 mm on the seams, 30 on the hem, none on a dart's lips.
    let mut ws = AllowanceWorkspace::new();
    let mut cuts: Vec<CutLine> = Vec::new();
    let mut notches: Vec<Vec<NotchMark>> = Vec::new();
    for (k, h) in halves.iter().enumerate() {
        let mut free = Vec::new();
        free_edges(&h.outline, &regions, &mut free);
        let mut hems = Vec::new();
        hem_edges(&h.outline, &free, &mut hems);
        let widths: Vec<f64> = (0..h.outline.edges.len())
            .map(|e| match () {
                () if h.outline.edges[e].kind == RimKind::Dart => 0.0,
                () if hems[e] => HEM_MM,
                () => 10.0,
            })
            .collect();
        let centre_x = fold_line(&h.outline, &h.kinds)
            .expect("a centre that holds")
            .map_or(0.0, |f| f.ends[0].x);
        let mut cut = CutLine::new();
        cut_line(
            &h.outline,
            Allowances {
                widths: &widths,
                centre_x,
                centre: &h.kinds,
            },
            &mut ws,
            &mut cut,
        )
        .unwrap_or_else(|e| panic!("{}: {e}", h.name));
        let mut marks = Vec::new();
        notch_marks(&h.outline, &widths, &cut, table.notches_of(k), &mut marks);
        cuts.push(cut);
        notches.push(marks);
    }
    let centres: Vec<Vec<Option<PrintCentre>>> = halves
        .iter()
        .map(|h| {
            h.kinds
                .iter()
                .map(|k| k.map(|kind| PrintCentre { kind, side: h.side }))
                .collect()
        })
        .collect();
    let pieces: Vec<PrintPiece<'_>> = halves
        .iter()
        .enumerate()
        .map(|(k, h)| PrintPiece {
            piece: &h.outline,
            cut_line: &cuts[k],
            notches: &notches[k],
            name: &h.name,
            // The open back is cut twice, one mirrored; the front once, on the fold.
            mirrored_pair: h.side == CentreSide::Back,
            centre: &centres[k],
            gather: &[],
        })
        .collect();
    assert!(cuts[0].fold.is_some() && cuts[1].fold.is_none());

    let dir = dir();
    let mut layout_ws = SheetWorkspace::new();
    for (paper, tag) in [(Paper::A4Tiled, "a4"), (Paper::A0, "a0")] {
        let mut sheet = Sheet::new();
        layout(&pieces, paper, &mut layout_ws, &mut sheet).expect("the garment fits");
        let meta = PrintMeta {
            lang: Lang::It,
            title: "Corpetto",
            size_label: &format!("Taglia {GOLDEN_SIZE}"),
            body: &[],
            hem: false,
            centres: &[],
            openings: &[],
            entry: None,
            edging: &[],
            zips: &Zips::NONE,
            slits: &Zips::NONE,
            bands: &Bands::NONE,
            facings: &Facings::NONE,
            pockets: &mou_io::pdf::Pockets::NONE,
            laps: &mou_io::pdf::Laps::NONE,
            flies: &mou_io::pdf::Flies::NONE,
            collars: &mou_io::pdf::Collars::NONE,
            flounces: &mou_io::pdf::Flounces::NONE,
        };
        let mut bytes = Vec::new();
        write_pdf(&pieces, &table, &sheet, &meta, &mut bytes).expect("a pdf");
        let mut again = Vec::new();
        write_pdf(&pieces, &table, &sheet, &meta, &mut again).expect("a pdf");
        assert_eq!(bytes, again, "{tag}: same bytes");
        let text: String = bytes.iter().map(|&b| char::from(b)).collect();
        // The words, as the content stream writes them (the dash is the octal escape \227).
        for said in [
            "(CENTRO DAVANTI \\227 sulla piega del tessuto)",
            "(CENTRO DIETRO \\227 aperto)",
            "(Tagliare 1 sulla piega)",
        ] {
            assert!(text.contains(said), "{tag}: {said}");
        }
        assert!(text.contains("0.028"), "{tag}: the line of the fold");
        let (count, _) = pages(&bytes);
        // The order of sewing takes a second page of the cover.
        assert_eq!(count, sheet.pages.len() + 2, "{tag}");
        std::fs::write(dir.join(format!("corpetto-piega-{tag}.pdf")), &bytes)
            .expect("a file to look at");
    }
}
