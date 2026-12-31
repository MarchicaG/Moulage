//! The words of a sheet, "B1 · sheet 2 of 2", are on none of the lines and the words of the pieces: on
//! both papers, at one size and nested, for every document.

#[path = "common/documents.rs"]
mod documents;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use glam::DVec2;
use mou_core::{Command, Engine, GestureId, Lang, Mode, Paper};

fn export(engine: &mut Engine, paper: Paper, sizes: &[u32]) -> Vec<u8> {
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.settle();
    engine.take_export()
}

/// Whether the segment from `a` to `b` passes through the box `area` (Liang and Barsky 1984).
fn passes(a: DVec2, b: DVec2, area: [DVec2; 2]) -> bool {
    let along = b - a;
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for k in 0..2 {
        if along[k].abs() < 1e-12 {
            if a[k] < area[0][k] || a[k] > area[1][k] {
                return false;
            }
            continue;
        }
        let ends = [area[0][k], area[1][k]].map(|x| (x - a[k]) / along[k]);
        from = from.max(ends[0].min(ends[1]));
        to = to.min(ends[0].max(ends[1]));
    }
    from <= to
}

#[test]
fn the_words_of_a_sheet_are_on_nothing_else() {
    let (mut sheets, mut moved, mut grounds) = (0, 0, 0);
    for (name, json) in documents::documents() {
        let mut engine = Engine::new();
        engine.submit(Command::SetLanguage { lang: Lang::En });
        engine.submit(Command::LoadDocument { json });
        engine.submit(Command::ApplySize {
            size: 44,
            gesture: GestureId(1),
        });
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        engine.settle();
        for paper in [Paper::A4, Paper::A0] {
            for sizes in [&[][..], &[38, 40, 42, 44, 46, 48, 50, 52, 54]] {
                let pdf = pdf_read::read(&export(&mut engine, paper, sizes));
                for page in &pdf.pages {
                    let is_label = |t: &str| t.contains(" \u{B7} sheet ");
                    let Some(label) = page.written.iter().find(|w| is_label(&w.text)) else {
                        continue;
                    };
                    sheets += 1;
                    // From the corner of the paper, where nothing else is there.
                    let border = if paper == Paper::A4 { 8.0 } else { 10.0 };
                    let usual = DVec2::new(12.0, 6.0) + border;
                    moved += u32::from(label.at.distance(usual) > 0.1);
                    let what = format!("{name} {paper:?} {sizes:?}: {}", label.text);
                    // The table of widths of the reader is not exact.
                    let own = [
                        label.at - DVec2::new(0.0, 2.3),
                        label.at + DVec2::new(0.95 * label.len_mm(), 0.0),
                    ];
                    let on_paper = own[0].cmpge(DVec2::ZERO).all();
                    assert!(on_paper && own[1].x < pdf.paper_mm.x, "{what}: {own:?}");
                    // With no place free, on a white ground of their own.
                    let covers =
                        |g: &[DVec2; 2]| g[0].cmple(own[0]).all() && g[1].cmpge(own[1]).all();
                    if page.grounds.iter().any(covers) {
                        grounds += 1;
                        continue;
                    }
                    // The crosses at the corners too.

                    for path in page.paths.iter().filter(|p| !p.rect) {
                        let hit = path.pts.windows(2).find(|w| passes(w[0], w[1], own));
                        assert!(
                            hit.is_none(),
                            "{what}: on a line {hit:?} {} {own:?}",
                            path.width_mm
                        );
                    }
                    for other in page.written.iter().filter(|w| !is_label(&w.text)) {
                        let end = other.at + other.along * 0.95 * other.len_mm();
                        assert!(!passes(other.at, end, own), "{what}: on {}", other.text);
                    }
                }
            }
        }
    }
    println!("{moved} of {sheets} sheets have them at another place, {grounds} on a ground");
    assert!(grounds * 100 < sheets, "{grounds} of {sheets} on a ground");
    assert!(sheets > 1000 && moved > 0, "{moved} of {sheets}");
}

/// Nested, the name of a piece is on no cutting line of any size, and the numbers of the sizes are not
/// one on the other.
#[test]
fn the_name_and_the_numbers_of_the_sizes_are_clear() {
    let (mut names, mut numbers) = (0, 0);
    for (name, json) in documents::documents() {
        let mut engine = Engine::new();
        engine.submit(Command::SetLanguage { lang: Lang::En });
        engine.submit(Command::LoadDocument { json });
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        engine.settle();
        let sizes = [38, 40, 42, 44, 46, 48, 50, 52, 54];
        let pdf = pdf_read::read(&export(&mut engine, Paper::A0, &sizes));
        for page in &pdf.pages {
            // Under the name, the sizes; a collar has them on one line with the copies.
            for word in page
                .written
                .iter()
                .filter(|w| w.text == "Sizes IT 38-40-42-44-46-48-50-52-54")
            {
                let half = 0.45 * word.len_mm();
                let middle = word.at + word.along * half / 0.9;
                let (a, b) = (middle - word.along * half, middle + word.along * half);
                let own = [a.min(b) - 1.0, a.max(b) + 1.0];
                for path in page
                    .paths
                    .iter()
                    .filter(|p| (p.width_mm - 0.35).abs() < 1e-3)
                {
                    let hit = path.pts.windows(2).any(|w| passes(w[0], w[1], own));
                    assert!(!hit, "{name}: a name on a line at {middle}");
                }
                names += 1;
            }
            let is_size = |w: &&pdf_read::Written| {
                w.bold
                    && (w.size_pt - 9.0).abs() < 1e-6
                    && w.text.parse().is_ok_and(|n: u32| sizes.contains(&n))
            };
            let spots: Vec<DVec2> = page
                .written
                .iter()
                .filter(is_size)
                .map(|w| (w.corners()[0] + w.corners()[2]) / 2.0)
                .collect();
            for (k, a) in spots.iter().enumerate() {
                let near = spots[..k].iter().find(|b| a.distance(**b) < 2.5);
                assert!(near.is_none(), "{name}: two sizes at {a}");
            }
            numbers += spots.len();
        }
    }
    println!("{names} names, {numbers} numbers");
    assert!(names > 60 && numbers > 1000, "{names} {numbers}");
}
