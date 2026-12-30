//! Sizes printed one on the other whose waistbands are not alike (D189): cut in another number
//! of parts, or missing at some sizes. They nest all the same; what each size cuts is measured
//! on the paper against the border it is sewn to.
//!
//! With `MOU_BAND_OUT=<dir>` the PDFs to look at are written there.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use glam::DVec2;
use mou_core::scene::GarmentBand;
use mou_core::{
    BandProblem, Closure, ClosureFrom, ClosureKind, Command, CurveId, Edit, Engine, GestureId,
    Mode, Paper, Slit,
};
use mou_pattern::band::BandPart;
use pdf_read::{Page, Path, Pdf};

const HEM: CurveId = CurveId(1);
const SIDE: CurveId = CurveId(2);
const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
const PAPERS: [(Paper, &str); 2] = [(Paper::A4, "a4"), (Paper::A0, "a0")];
/// A length read from the file, mm.
const READ_MM: f64 = 0.02;

fn load(name: &str) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    size(&mut engine, 44);
    engine
}

fn size(engine: &mut Engine, size: u32) {
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn edit(engine: &mut Engine, edit: Edit) {
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn print(engine: &mut Engine, paper: Paper, sizes: &[u32], name: &str) -> Pdf {
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let pdf = engine.take_export();
    let why = engine.write_update_json().unwrap_or_default();
    assert!(pdf.starts_with(b"%PDF-"), "no PDF of {name}: {why}");
    if let Some(dir) = std::env::var_os("MOU_BAND_OUT") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("a directory");
        std::fs::write(dir.join(format!("{name}.pdf")), &pdf).expect("written");
    }
    pdf_read::read(&pdf)
}

/// The cover, and the sheets.
fn parts(pdf: &Pdf) -> (String, &[Page]) {
    let sheet = |t: &String| t.contains(" \u{B7} foglio ");
    let first = pdf.pages.iter().position(|p| p.texts.iter().any(sheet));
    let (cover, sheets) = pdf.pages.split_at(first.expect("a sheet"));
    let said: Vec<String> = cover.iter().flat_map(|p| p.texts.clone()).collect();
    (said.join(" "), sheets)
}

fn has(said: &str, what: &str) {
    assert!(said.contains(what), "no \"{what}\" in: {said}");
}

/// No name of a strip is written across a long line: the grain, the fold, the seam.
fn names_off_the_grain(sheets: &[Page], what: &str) {
    for page in sheets {
        let names = page.written.iter();
        for name in names.filter(|w| w.text.starts_with("Cinturino ")) {
            let corners = name.corners();
            for (_, a, b) in segments(&page.paths).filter(|(_, a, b)| a.distance(*b) > 60.0) {
                let side = |p: &DVec2| (b - a).perp_dot(*p - a) > 0.0;
                let first = side(&corners[0]);
                let along = (name.at - a).dot((b - a).normalize());
                let beside = (0.0..=a.distance(b)).contains(&along);
                assert!(
                    !beside || corners.iter().all(|c| side(c) == first),
                    "{what}: {}",
                    name.text
                );
            }
        }
    }
}

/// Nothing is cut off the cover: what to buy, how to finish, the last line of the seams.
fn whole_cover(said: &str, last: &str) {
    has(said, "con il drittofilo nel senso della lunghezza.");
    has(said, "Come si fa ogni cucitura");
    let (letter, line) = last.split_once(' ').expect("a letter");
    has(said, line);
    assert!(said.trim_end().ends_with(letter), "{said}");
}

fn segments(paths: &[Path]) -> impl Iterator<Item = (&Path, DVec2, DVec2)> {
    paths
        .iter()
        .flat_map(|p| p.pts.windows(2).map(move |w| (p, w[0], w[1])))
}

/// The bands of a size, and how long the border of each is: the edges it is sewn to, as printed,
/// each as many times as the garment has it.
fn bands(engine: &Engine) -> Vec<(GarmentBand, f64)> {
    let pattern = &engine.scene().pattern;
    let pieces: Vec<_> = pattern.seam_pieces().collect();
    let held = pattern.bands().bands().iter();
    held.filter(|b| b.problem.is_none())
        .map(|b| {
            let long = b.edges.iter().map(|e| {
                let outline = pattern.opened(pieces[e.piece as usize]).expect("flat");
                outline.edges[e.edge as usize].len_mm
            });
            (b.clone(), long.sum())
        })
        .collect()
}

/// On A0: every part of the band of size `k` from the largest is on one strip, as long as it is,
/// ended by a line of its size, with its notches; all the parts together are the border.
fn measured(sheets: &[Page], k: usize, (band, border): &(GarmentBand, f64), what: &str) {
    let dash: &[f64] = k
        .checked_sub(1)
        .map_or(&[], |k| mou_io::pdf::SIZE_DASHES_MM[k]);
    let own = |p: &Path| {
        p.dash_mm.len() == dash.len()
            && (p.width_mm - 0.35).abs() < 1e-3
            && p.dash_mm
                .iter()
                .zip(dash)
                .all(|(a, b)| (a - b).abs() < 0.01)
    };
    let mut total = 0.0;
    for (j, part) in band.piece.parts.iter().enumerate() {
        let mut found = Vec::new();
        for page in sheets {
            let folds = page.paths.iter().filter(|p| {
                (p.width_mm - 0.25).abs() < 1e-3
                    && p.dash_mm.first().is_some_and(|d| (d - 5.0).abs() < 0.01)
            });
            for (_, a, b) in folds.flat_map(|p| segments(std::slice::from_ref(p))) {
                let along = (b - a).normalize();
                let read = |p: DVec2| [(p - a).dot(along), along.perp_dot(p - a)];
                let end = segments(&page.paths).find(|(p, c, d)| {
                    let ([s, up], [t, down]) = (read(*c), read(*d));
                    own(p)
                        && (s - t).abs() < READ_MM
                        && up * down < 0.0
                        && (up - down).abs() < 150.0
                        && (s - part.len_mm - 10.0).abs() < READ_MM
                });
                let Some((_, c, _)) = end else { continue };
                let notches = band.piece.notches_of(j).iter().filter(|n| !n.corner);
                let all = notches.clone().all(|n| {
                    segments(&page.paths).any(|(p, c, d)| {
                        let ([s, up], [t, _]) = (read(c), read(d));
                        (p.width_mm - 0.5).abs() < 1e-3
                            && (s - n.at_mm).abs() < READ_MM
                            && (t - n.at_mm).abs() < READ_MM
                            && up.abs() < 100.0
                    })
                });
                // The strip is drawn all along it.
                let whole = a.distance(b) > part.len_mm - READ_MM;
                if all && whole {
                    found.push(read(c)[0] - 10.0);
                }
            }
        }
        // Two parts can be as long as each other, one on each side.
        let same = |p: &&BandPart| (p.len_mm - part.len_mm).abs() < READ_MM;
        let same = band.piece.parts.iter().filter(same).count();
        assert_eq!(found.len(), same, "{what}: part {j} of {}", part.len_mm);
        total += found[0];
    }
    let sewn = total - band.piece.overlap_mm;
    assert!((sewn - border).abs() < 1.0, "{what}: {sewn} for {border}");
}

/// The hem of the guided skirt has a band in two parts at some sizes and in three at others: the
/// nine sizes print together, each with parts as long as its border, on A4 and on A0.
#[test]
fn sizes_with_another_number_of_parts_nest() {
    let mut engine = load("gonna-guidata");
    let mm = Some(40.0);
    edit(&mut engine, Edit::SetBand { curve: HEM, mm });
    let all: Vec<_> = SIZES
        .iter()
        .rev()
        .map(|&s| {
            size(&mut engine, s);
            bands(&engine).remove(0)
        })
        .collect();
    let counts: Vec<usize> = all.iter().map(|(b, _)| b.piece.parts.len()).collect();
    assert_eq!(counts, [3, 3, 3, 3, 3, 2, 2, 2, 2]);
    size(&mut engine, 44);
    for (paper, tag) in PAPERS {
        let name = format!("orlo-38-54-{tag}");
        let pdf = print(&mut engine, paper, &SIZES, &name);
        let (said, sheets) = parts(&pdf);
        has(&said, "I pezzi del cinturino non sono gli stessi per tutte");
        let words: Vec<&String> = sheets.iter().flat_map(|p| &p.texts).collect();
        names_off_the_grain(sheets, &name);
        // Whole on the cover, however many pieces it lists.
        whole_cover(&said, "C Cinturino con Pezzo 1 e Pezzo 2: 1792,3 mm");
        // At 38 the joint of the two parts is on the other side: a drawing of its own. The two sides
        // are as good as each other, and the last digits of a length choose: with another CPU or
        // libm it is 44 that stands alone, or none.
        let mac = cfg!(all(target_os = "macos", target_arch = "aarch64"));
        let two: &[&str] = if mac || said.contains("taglie 40, 42 e 44:") {
            &["taglie 40, 42 e 44", "taglia 38"]
        } else if said.contains("taglie 38, 40 e 42:") {
            &["taglie 38, 40 e 42", "taglia 44"]
        } else {
            &["taglie 38, 40, 42 e 44"]
        };
        let mut drawn = vec![(3, "taglie 46, 48, 50, 52 e 54")];
        drawn.extend(two.iter().map(|label| (2, *label)));
        for (count, label) in drawn {
            for part in 1..=count {
                let piece = format!("Cinturino {part} di {count}, {label}: tagliare 1");
                has(&said, &piece);
            }
            let label = format!("T{}", &label[1..]);
            let times = words.iter().filter(|w| ***w == label).count();
            assert_eq!(times, count, "{name}: \"{label}\" in {words:?}");
        }
        if paper == Paper::A0 {
            for (k, band) in all.iter().enumerate() {
                measured(sheets, k, band, &format!("{name}, layer {k}"));
            }
        }
    }
    // Sizes in as many parts say nothing of it, as before.
    let alike: Vec<u32> = SIZES
        .iter()
        .rev()
        .zip(&counts)
        .filter(|(_, c)| **c == counts[0])
        .map(|(s, _)| *s)
        .collect();
    let pdf = print(&mut engine, Paper::A0, &alike, "orlo-uguali");
    let (said, _) = parts(&pdf);
    has(
        &said,
        "I lati lunghi del cinturino sono uguali per tutte le taglie",
    );
    assert!(!said.contains("non sono gli stessi"), "{said}");
}

/// The guided skirt with a band at the hem, a zip of `zip_mm` from the waist and a slit below.
fn slit_under_zip(zip_mm: f64) -> Engine {
    let mut engine = load("gonna-guidata");
    let closure = Some(Closure {
        from: ClosureFrom::Start,
        mm: Some(zip_mm),
        kind: ClosureKind::Zip,
    });
    let curve = SIDE;
    edit(&mut engine, Edit::SetClosure { curve, closure });
    let slit = Some(Slit {
        from: ClosureFrom::End,
        mm: 200.0,
    });
    edit(&mut engine, Edit::SetSlit { curve, slit });
    let mm = Some(40.0);
    edit(&mut engine, Edit::SetBand { curve: HEM, mm });
    engine
}

/// The hem is a step of the sizes that have no band there, whether the largest is one or not;
/// and the label of the sheet is clear of the numbers of the sizes.
#[test]
fn the_hem_is_for_the_sizes_without_a_band() {
    for (zip_mm, sizes, hemmed) in [(585.0, [38, 50], 38), (590.0, [44, 54], 54)] {
        let mut engine = slit_under_zip(zip_mm);
        for s in sizes {
            size(&mut engine, s);
            assert_eq!(bands(&engine).is_empty(), s == hemmed, "{zip_mm} at {s}");
        }
        for (paper, tag) in PAPERS {
            let name = format!("orlo-{}-{}-{tag}", sizes[0], sizes[1]);
            let pdf = print(&mut engine, paper, &sizes, &name);
            let (said, sheets) = parts(&pdf);
            has(&said, &format!(". Taglia {hemmed}: fai l'orlo."));
            assert_eq!(said.matches("ai l'orlo").count(), 1, "{said}");
            // The slit has room where the band has not: its steps are of that size alone.
            has(
                &said,
                &format!("Taglia {hemmed}: a sinistra parti dal cerchietto dello spacco"),
            );
            has(
                &said,
                &format!(". Taglia {hemmed}: rifinisci lo spacco in A, a sinistra"),
            );
            for page in sheets {
                clear_label(page, &name);
            }
        }
    }
}

/// No number of a size is written on the label of the sheet.
fn clear_label(page: &Page, what: &str) {
    let bounds = |c: [DVec2; 4]| {
        c.iter()
            .fold([c[0]; 2], |b, p| [b[0].min(*p), b[1].max(*p)])
    };
    let written = || page.written.iter();
    let label = written().find(|w| w.text.contains(" \u{B7} foglio "));
    let label = bounds(label.expect("a label").corners());
    for number in written().filter(|w| w.text.parse::<u32>().is_ok_and(|n| SIZES.contains(&n))) {
        let [lo, hi] = bounds(number.corners());
        let apart = lo.cmpgt(label[1]).any() || hi.cmplt(label[0]).any();
        assert!(apart, "{what}: {} on the label", number.text);
    }
}

/// A slit up the side that has room at some sizes only, below a long zip: at those the band of
/// the hem is refused, the largest among them; the others have it, and the cover says who.
#[test]
fn a_band_missing_at_some_sizes_nests() {
    let mut engine = slit_under_zip(585.0);
    let all: Vec<_> = SIZES
        .iter()
        .rev()
        .map(|&s| {
            size(&mut engine, s);
            let problem = engine.scene().pattern.view().bands[0].problem;
            assert!(matches!(problem, None | Some(BandProblem::Slit)));
            bands(&engine).pop()
        })
        .collect();
    let on: Vec<u32> = SIZES
        .iter()
        .rev()
        .zip(&all)
        .filter(|(_, b)| b.is_some())
        .map(|(s, _)| *s)
        .collect();
    assert_eq!(on, [52, 50, 48, 46, 44]);
    size(&mut engine, 44);
    let mut covers: Vec<Vec<String>> = Vec::new();
    for (paper, tag) in PAPERS {
        let name = format!("manca-38-54-{tag}");
        let pdf = print(&mut engine, paper, &SIZES, &name);
        let (said, sheets) = parts(&pdf);
        has(
            &said,
            "Attenzione: alle taglie 38, 40, 42 e 54 manca il cinturino che hai chiesto. Da \
             quel bordo parte uno spacco",
        );
        whole_cover(
            &said,
            "C Cinturino con Pezzo 1 e Pezzo 2: 1766,4 mm (taglia 52)",
        );
        has(&said, "Ti serve una cerniera di 59 cm");
        has(&said, "Taglie 38, 40, 42 e 54: fai l'orlo.");
        has(&said, "Taglie 44, 46, 48, 50 e 52: prepara il cinturino");
        assert!(!said.contains(". Prepara il cinturino"), "{said}");
        let letter = all.iter().flatten().next().expect("a band").0.label;
        let letter = mou_pattern::seams::letters(letter).as_str().to_owned();
        let front = pdf.pages.len() - sheets.len();
        let texts = pdf.pages[..front].iter().flat_map(|p| p.texts.clone());
        covers.push(texts.skip_while(|t| t != "Taglie").collect());
        let words = sheets.iter().flat_map(|p| &p.texts);
        // On the two edges of the garment and on the strips.
        assert!(words.filter(|w| **w == letter).count() >= 4, "{name}");
        if paper == Paper::A0 {
            for (k, band) in all.iter().enumerate() {
                if let Some(band) = band {
                    measured(sheets, k, band, &format!("{name}, layer {k}"));
                }
            }
        }
    }
    // After the pieces, the pages of A4 say all that the one of A0 says; the title over where the
    // seams are goes first when there is no room.
    for line in covers[1].iter().filter(|line| *line != "Cuciture") {
        assert!(covers[0].contains(line), "\"{line}\" is lost");
    }
}
