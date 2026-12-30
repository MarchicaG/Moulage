//! The A4 sheets of a piece make one piece of paper when they are taped (D153): no sheet under it is
//! missing, one with nothing drawn on it neither, and each is beside another along a whole side.
//!
//! Every document, at the nine sizes of the table and with all of them nested. Read from the file:
//! the cutting lines and the folds of all the sheets, put together as the labels say, close round
//! the paper of the pieces.

#[path = "common/documents.rs"]
mod documents;
#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use std::collections::BTreeSet;

use glam::DVec2;
use mou_core::{Command, Engine, GestureId, Mode, Paper};
use mou_pattern::sheet::Paper as SheetPaper;

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
/// The side of a cell of the plane, mm.
const CELL_MM: f64 = 2.0;
/// The width of the line of the fold, mm.
const FOLD_MM: f64 = 0.5;
/// That of the folds of a collar with the sizes nested, one for each size, side by side, mm.
const FAN_MM: f64 = 0.18;

fn export(engine: &mut Engine, sizes: &[u32], what: &str) -> Vec<u8> {
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    for _ in 0..mou_core::SETTLE_MAX_UPDATES {
        engine.process();
        let json = engine.write_update_json().unwrap_or_default();
        assert!(!json.contains("commandRejected"), "{what}: {json}");
        if json.contains("exportReady") {
            return engine.take_export();
        }
    }
    panic!("{what}: no export");
}

/// The row and the column of a sheet, from its label: "B3 \u{b7} foglio 5 di 14".
fn place(page: &pdf_read::Page) -> Option<[usize; 2]> {
    let label = page.texts.iter().find(|t| t.contains(" foglio "))?;
    let code = label.split(' ').next()?;
    let col = code.trim_start_matches(|c: char| c.is_ascii_uppercase());
    let letters = code[..code.len() - col.len()].bytes();
    let row = letters.fold(0, |r, c| r * 26 + usize::from(c - b'A') + 1);
    Some([row - 1, col.parse::<usize>().ok()? - 1])
}

/// The segment in parts of `most` mm at most.
fn split(a: DVec2, b: DVec2, most: f64) -> Vec<[DVec2; 2]> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = (a.distance(b) / most).ceil().max(1.0) as u32;
    let at = |k: u32| a.lerp(b, f64::from(k) / f64::from(count));
    (0..count).map(|k| [at(k), at(k + 1)]).collect()
}

/// The plane of the layout in cells, one empty all round.
struct Plane {
    wide: usize,
    cells: Vec<Cell>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cell {
    /// Not looked at from outside: in the end, the paper of the pieces.
    Paper,
    Line,
    Outside,
    /// Paper or a line, of a piece already taken.
    Taken,
}

impl Plane {
    fn new(rows: usize, cols: usize) -> Self {
        let paper = SheetPaper::A4Tiled;
        #[allow(clippy::cast_precision_loss)]
        let size = DVec2::new(cols as f64, rows as f64) * paper.step_mm() + paper.printable_mm();
        let [wide, high] = Self::cell(size).map(|n| n + 4);
        Self {
            wide,
            cells: vec![Cell::Paper; wide * high],
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn cell(p: DVec2) -> [usize; 2] {
        let q = (p / CELL_MM + 2.0).max(DVec2::ZERO);
        [q.x as usize, q.y as usize]
    }

    /// The middle of a cell in the plane.
    #[allow(clippy::cast_precision_loss)]
    fn middle(&self, index: usize) -> DVec2 {
        let at = DVec2::new((index % self.wide) as f64, (index / self.wide) as f64);
        (at - 1.5) * CELL_MM
    }

    fn line(&mut self, a: DVec2, b: DVec2) {
        for ends in split(a, b, CELL_MM / 8.0) {
            for [col, row] in ends.map(Self::cell) {
                self.cells[row * self.wide + col] = Cell::Line;
            }
        }
    }

    /// From the cell `start` on, those side by side for which `takes`, made `into`.
    fn flood(&mut self, start: usize, takes: impl Fn(Cell) -> bool, into: Cell) -> Vec<usize> {
        self.cells[start] = into;
        let mut found = vec![start];
        let mut next = 0;
        while let Some(&at) = found.get(next) {
            next += 1;
            let (x, wide) = (at % self.wide, self.wide);
            let beside = [
                (x > 0).then(|| at - 1),
                (x + 1 < wide).then_some(at + 1),
                at.checked_sub(wide),
                Some(at + wide).filter(|&n| n < self.cells.len()),
            ];
            for n in beside.into_iter().flatten() {
                if self.cells[n] != into && takes(self.cells[n]) {
                    self.cells[n] = into;
                    found.push(n);
                }
            }
        }
        found
    }
}

/// Checks the print; how many of its pieces have a sheet that says it is their middle.
fn check(bytes: &[u8], what: &str) -> usize {
    let paper = SheetPaper::A4Tiled;
    let (step, printable) = (paper.step_mm(), paper.printable_mm());
    let pdf = pdf_read::read(bytes);
    let sheets: Vec<_> = (pdf.pages.iter())
        .filter_map(|page| place(page).map(|at| (at, page)))
        .collect();
    let most = |axis: usize| {
        sheets
            .iter()
            .map(|(at, _)| at[axis])
            .max()
            .expect("a sheet")
    };
    let mut plane = Plane::new(most(0), most(1));
    #[allow(clippy::cast_precision_loss)]
    let corner = |[row, col]: [usize; 2]| DVec2::new(col as f64, row as f64) * step;
    let within = |at: [usize; 2], p: DVec2, by: f64| {
        let q = p - corner(at);
        q.cmpge(DVec2::splat(-by)).all() && q.cmple(printable + by).all()
    };
    for &(at, page) in &sheets {
        for path in &page.paths {
            let of_piece =
                [pdf_read::CUT_MM, FOLD_MM, FAN_MM].map(|w| (path.width_mm - w).abs() < 1e-3);
            if path.rect || path.curved || path.gray != 0.0 || !of_piece.contains(&true) {
                continue;
            }
            let shift = corner(at) - paper.border_mm();
            for w in path.pts.windows(2) {
                for [p, q] in split(w[0] + shift, w[1] + shift, CELL_MM) {
                    // What the sheet shows, not what it cuts off.
                    if within(at, p, 0.0) || within(at, q, 0.0) {
                        plane.line(p, q);
                    }
                }
            }
        }
    }
    plane.flood(0, |c| c == Cell::Paper, Cell::Outside);
    let mut inner = 0;
    let mut pieces = 0;
    while let Some(start) = plane.cells.iter().position(|&c| c == Cell::Paper) {
        pieces += 1;
        let own = plane.flood(
            start,
            |c| matches!(c, Cell::Paper | Cell::Line),
            Cell::Taken,
        );
        let own: Vec<DVec2> = own.iter().map(|&k| plane.middle(k)).collect();
        for &p in &own {
            let on = sheets.iter().any(|&(at, _)| within(at, p, CELL_MM));
            assert!(on, "{what}: no sheet under the piece at {p}");
        }
        // Its sheets, and those side by side with some of it on both.
        let under: Vec<[usize; 2]> = (sheets.iter().map(|&(at, _)| at))
            .filter(|&at| own.iter().any(|&p| within(at, p, -CELL_MM)))
            .collect();
        let mut group = BTreeSet::from([under[0]]);
        let mut next = vec![under[0]];
        while let Some(a) = next.pop() {
            for &b in &under {
                let beside = a[0].abs_diff(b[0]) + a[1].abs_diff(b[1]) == 1;
                let taped = || (own.iter()).any(|&p| within(a, p, 0.0) && within(b, p, 0.0));
                if beside && !group.contains(&b) && taped() {
                    group.insert(b);
                    next.push(b);
                }
            }
        }
        assert_eq!(
            group.len(),
            under.len(),
            "{what}: a piece in two: {under:?}"
        );
        let middle = |at: &&[usize; 2]| {
            let page = sheets.iter().find(|(b, _)| b == *at).expect("a sheet").1;
            page.texts.iter().any(|t| t == "centro del pezzo")
        };
        inner += usize::from(under.iter().any(|at| middle(&at)));
    }
    assert!(pieces > 0, "{what}: no piece");
    // A line that closes round nothing: a piece with a side on a sheet that is missing.
    assert!(
        !plane.cells.contains(&Cell::Line),
        "{what}: a cutting line that does not close"
    );
    inner
}

fn all(sizes: &[&[u32]]) {
    let documents = documents::documents();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let inner = std::sync::atomic::AtomicUsize::new(0);
    let order = std::sync::atomic::Ordering::Relaxed;
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some((name, json)) = documents.get(next.fetch_add(1, order)) {
                    for &sizes in sizes {
                        let what = format!("{name} {sizes:?}");
                        let mut engine = Engine::new();
                        lang::italian(&mut engine);
                        engine.submit(Command::LoadDocument { json: json.clone() });
                        engine.submit(Command::ApplySize {
                            size: sizes[0],
                            gesture: GestureId(1),
                        });
                        engine.submit(Command::SetMode {
                            mode: Mode::Pattern,
                        });
                        assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES, "{what}");
                        let nested = if sizes.len() > 1 { sizes } else { &[] };
                        inner.fetch_add(check(&export(&mut engine, nested, &what), &what), order);
                    }
                }
            });
        }
    });
    assert!(inner.into_inner() > 0, "no piece with a sheet all inside");
}

#[test]
fn the_sheets_of_a_piece_are_taped_side_to_side_at_every_size() {
    all(&SIZES.each_ref().map(std::slice::from_ref));
}

#[test]
fn the_sheets_of_a_piece_are_taped_side_to_side_with_the_sizes_nested() {
    all(&[&SIZES, &[38, 44, 54]]);
}
