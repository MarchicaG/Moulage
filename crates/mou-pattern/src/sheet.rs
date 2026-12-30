//! Layout of the pieces on the sheets (D38).
//!
//! The **table**: where each piece lies in the view of the pattern
//! (M2-T16); and the **sheets** of the print, [`layout`] (M2-T28, D38).
//!
//! # The table
//!
//! The pieces are laid out in a grid, in the order they are given (the
//! caller gives them by id), row after row from the top left; y is down, as
//! in [`PatternPiece`]. A column is as wide as its widest piece, a row as
//! tall as its tallest; each piece is at the top left of its cell; `gap_mm`
//! separates columns and rows.
//!
//! The number of columns depends only on **how many** pieces there are
//! ([`table_columns`]), never on their sizes. So while a line is dragged
//! and a piece changes shape, no piece changes cell: every position is a
//! continuous function of the sizes (a piece that grows by a millimetre
//! pushes the columns to its right, or the rows below, by a millimetre at
//! most). Pieces change cell only when a piece is added or removed: one
//! added at the end leaves the others where they are until the grid gets a
//! column more.

use glam::DVec2;
use mou_math::orient2d;

use crate::allowance::{CutLine, NotchMark};
use crate::outline::{CentreKind, PatternPiece};
use crate::strips::{MAX_PARTS, Strip, StripPlacement, StripWork};

mod fill;

use fill::Fill;

/// Up to this many pieces lie in one row.
pub const TABLE_ROW_MIN: usize = 4;

/// Columns of the table for `count` pieces: one row up to
/// [`TABLE_ROW_MIN`], then the smallest `c` with `c² ≥ 2 · count`: twice as
/// many columns as rows, since a piece, grain upright, is taller than wide.
pub fn table_columns(count: usize) -> usize {
    let mut columns = TABLE_ROW_MIN;
    while columns * columns < 2 * count {
        columns += 1;
    }
    columns
}

/// Lays the pieces out on the table, `gap_mm` apart: `out[i]` is where the
/// origin of the frame of piece `i` goes, so that the piece covers
/// `out[i] + bbox`. Returns the size of the table: the box of all the
/// pieces, from the origin. See the [module docs](self).
///
/// The boxes never overlap; with a positive gap they do not touch. A piece
/// with no outline takes no room. A gap that is negative or not a number
/// counts as zero. Deterministic; does not allocate once `out` has the
/// capacity.
pub fn table(pieces: &[&PatternPiece], gap_mm: f64, out: &mut Vec<DVec2>) -> DVec2 {
    lay_out(
        pieces.len(),
        |i| {
            let piece = pieces[i];
            (!piece.is_empty()).then_some(piece.bbox)
        },
        gap_mm,
        out,
    )
}

/// [`table`] for pieces given by their boxes, smallest corner then largest,
/// in the frame of each piece: what a piece takes may be more than its
/// outline (its cutting line, [`CutLine::bbox`](crate::allowance::CutLine::bbox)).
/// `out[i]` is where the origin of the frame of piece `i` goes, so that it
/// covers `out[i] + boxes[i]`. A box that is not finite, or whose largest
/// corner is below its smallest, takes no room.
///
/// Deterministic; does not allocate once `out` has the capacity.
pub fn table_boxes(boxes: &[[DVec2; 2]], gap_mm: f64, out: &mut Vec<DVec2>) -> DVec2 {
    lay_out(boxes.len(), |i| Some(boxes[i]), gap_mm, out)
}

/// The grid of [`table`], for `count` pieces whose boxes `bbox` gives;
/// `None`: no room.
fn lay_out(
    count: usize,
    bbox: impl Fn(usize) -> Option<[DVec2; 2]>,
    gap_mm: f64,
    out: &mut Vec<DVec2>,
) -> DVec2 {
    let gap = gap_mm.max(0.0);
    let columns = table_columns(count);
    out.clear();
    out.resize(count, DVec2::ZERO);
    let corner = |i: usize| {
        bbox(i).filter(|b| b[0].is_finite() && b[1].is_finite() && b[1].cmpge(b[0]).all())
    };
    let room = |i: usize| corner(i).map_or(DVec2::ZERO, |b| b[1] - b[0]);
    // Columns: each as wide as the widest piece in it. An empty one takes
    // no room and no gap.
    let mut table = DVec2::ZERO;
    let mut x = 0.0;
    for column in 0..columns.min(count) {
        let mut width: f64 = 0.0;
        for i in (column..count).step_by(columns) {
            out[i].x = x;
            width = width.max(room(i).x);
        }
        if width > 0.0 {
            table.x = x + width;
            x += width + gap;
        }
    }
    // Rows: each as tall as the tallest piece in it.
    let mut y = 0.0;
    for (row, cells) in out.chunks_mut(columns).enumerate() {
        let mut height: f64 = 0.0;
        for (column, at) in cells.iter_mut().enumerate() {
            at.y = y;
            height = height.max(room(row * columns + column).y);
        }
        if height > 0.0 {
            table.y = y + height;
            y += height + gap;
        }
    }
    // From the corner of the cell to the origin of the frame of the piece.
    for (i, at) in out.iter_mut().enumerate() {
        if let Some(b) = corner(i) {
            *at -= b[0];
        }
    }
    table
}

// ---------------------------------------------------------------------------------------
// The sheets of the print (M2-T28, D38)
// ---------------------------------------------------------------------------------------

/// A square this long is printed on the first page of the PDF, the cover, next to the map
/// of the sheets: whoever prints measures it to be sure nothing was scaled. It is never on
/// a sheet of the layout, so it needs no room there (the PDF has one page more than the
/// sheets, M2-T29).
pub const TEST_SQUARE_MM: f64 = 100.0;
/// Space between the cutting lines of two pieces on the sheets, mm (D38).
pub const PIECE_GAP_MM: f64 = 15.0;
/// Space between the first piece and the edge of the printable area, mm: the crop marks
/// at the corners of a sheet stay clear of the pieces.
pub const EDGE_PAD_MM: f64 = 5.0;
/// Fewest and most columns of the strip of an [`Paper::A4Tiled`] print.
pub const A4_COLUMNS: [u32; 2] = [3, 5];
/// The most sheets a layout may have: more is an error ([`SheetError::TooManyPages`]).
pub const MAX_PAGES: usize = 2048;

/// How far past its cutting line a piece prints, mm: half the line, the end of a notch. A
/// sheet is left out only if the pieces stay this far inside what its neighbours print.
pub const LINE_REACH_MM: f64 = 0.5;
/// [`LINE_REACH_MM`] for sizes nested in each other: the number of a size is on its line.
pub const NUMBER_REACH_MM: f64 = 2.0;

/// The paper of a print.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Paper {
    /// Home printer: A4 sheets (210 x 297 mm) of which 8 mm all round does not print, in a
    /// grid that overlaps by 10 mm; glued together along the crop marks.
    #[default]
    A4Tiled,
    /// Copy shop: A0 sheets (841 x 1189 mm) of which 10 mm all round does not print, side
    /// by side with no overlap; as many as the pieces need.
    A0,
}

impl Paper {
    /// Size of one sheet of paper, mm.
    pub fn page_mm(self) -> DVec2 {
        match self {
            Self::A4Tiled => DVec2::new(210.0, 297.0),
            Self::A0 => DVec2::new(841.0, 1189.0),
        }
    }

    /// Width of the border that does not print, mm.
    pub fn border_mm(self) -> f64 {
        match self {
            Self::A4Tiled => 8.0,
            Self::A0 => 10.0,
        }
    }

    /// Size of the area of a sheet that prints, mm: the size of a [`PageRect`].
    pub fn printable_mm(self) -> DVec2 {
        self.page_mm() - DVec2::splat(2.0 * self.border_mm())
    }

    /// How much two neighbouring sheets of the grid have in common, mm.
    pub fn overlap_mm(self) -> f64 {
        match self {
            Self::A4Tiled => 10.0,
            Self::A0 => 0.0,
        }
    }

    /// Distance between the corners of two neighbouring sheets of the grid, mm.
    pub fn step_mm(self) -> DVec2 {
        self.printable_mm() - DVec2::splat(self.overlap_mm())
    }
}

/// How a piece lies on a sheet (M3-T06).
///
/// A piece that is turned is still the same piece: its grain line, drawn on it, turns with
/// it, so on the fabric nothing changes. Only whoever reads the sheet must know it: the
/// arrow of the grain stays on the piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Turn {
    /// As the piece is in its own frame.
    #[default]
    None,
    /// A quarter turn: a point `p` of the piece is at `at + (-p.y, p.x)` in the plane, that
    /// is clockwise on the sheet (y is down): the piece's x axis points down, its y axis left.
    Quarter,
}

impl Turn {
    /// `v` as it is in the plane once the piece is turned (a vector, or a point before
    /// adding [`Sheet::at`]).
    pub fn apply(self, v: DVec2) -> DVec2 {
        match self {
            Self::None => v,
            Self::Quarter => DVec2::new(-v.y, v.x),
        }
    }

    /// The box `b` (smallest corner then largest) after the turn, before adding [`Sheet::at`].
    pub fn apply_box(self, b: [DVec2; 2]) -> [DVec2; 2] {
        match self {
            Self::None => b,
            Self::Quarter => [DVec2::new(-b[1].y, b[0].x), DVec2::new(-b[0].y, b[1].x)],
        }
    }
}

/// A sheet to print: the area of the plane of the layout it carries.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageRect {
    /// Row in the grid, from the top, from 0.
    pub row: u32,
    /// Column in the grid, from the left, from 0.
    pub col: u32,
    /// Corners of the printable area, in the plane of the layout (y down): the crop marks
    /// go on them. The size is [`Paper::printable_mm`].
    pub min: DVec2,
    pub max: DVec2,
}

/// Where the pieces go on the sheets, and the sheets. See [`layout`].
///
/// The **plane** of the layout has its origin at the top left of the printable area of
/// the first sheet of the grid, x to the right and y down, in mm. The sheet of row `r` and
/// column `c` has its top left at `(c, r) * paper.step_mm()`. Reused from one call of
/// [`layout`] to the next.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sheet {
    pub paper: Paper,
    /// What the grid covers of the plane, all of it, empty sheets too: `(0, 0)` with no
    /// pieces.
    pub size_mm: DVec2,
    /// Where the origin of the frame of each piece goes, so that its cutting line covers
    /// `at[i] + cut_line.bbox`. In the order of the pieces; a piece with no cutting line
    /// is at the origin and takes no room.
    ///
    /// With a [`Turn`] other than `None`, the piece is turned first, around its origin:
    /// the point `p` is at `at[i] + turn[i].apply(p)`.
    pub at: Vec<DVec2>,
    /// How each piece is turned, as long as `at`: always [`Turn::None`] on A4, and on A0
    /// where turning the pieces does not save a sheet.
    pub turn: Vec<Turn>,
    /// The sheets to print: those with a piece on them (a piece, not just its box: a
    /// sheet that is inside a piece is printed, there is paper to cut there) that is not
    /// all on the sheets next to it too, in the overlap; by row and then column. The sheets of the grid that are not here are blank and left out; the
    /// rows and columns keep counting so that whoever glues knows where each goes.
    pub pages: Vec<PageRect>,
    /// Rows and columns of the grid, the blank ones included.
    pub rows: u32,
    pub cols: u32,
}

impl Sheet {
    /// An empty layout.
    pub fn new() -> Self {
        Self::default()
    }
}

/// Which centre of the garment an edge of a piece is on (M3-T18): the PDF names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CentreSide {
    /// The centre front.
    Front,
    /// The centre back.
    Back,
}

/// An edge of a piece on a centre of the garment, as the print needs it: what it is
/// ([`CentreKind`]) and which one it is (front or back: only the core knows, from the line
/// of the edge).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrintCentre {
    pub kind: CentreKind,
    pub side: CentreSide,
}

/// A free edge of a piece that was opened with "Arriccia" on (M3-T26b), as the print needs
/// it: no seam names it, so the piece carries what the edge is gathered to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrintGather {
    /// The printed length of the edge, opened, mm.
    pub from_mm: f64,
    /// Its length before the opening, mm: what it is gathered to.
    pub to_mm: f64,
    /// Eased rather than gathered: the ratio of the document is below
    /// [`crate::seams::GATHER_MIN_RATIO`].
    pub ease: bool,
}

/// A piece to print.
#[derive(Debug, Clone, Copy)]
pub struct PrintPiece<'a> {
    /// The outline: the seam line, grain, name place.
    pub piece: &'a PatternPiece,
    /// The cutting line, in the same frame: what a piece takes on the sheet.
    pub cut_line: &'a CutLine,
    /// The notches as they are drawn.
    pub notches: &'a [NotchMark],
    pub name: &'a str,
    /// "Cut two, one mirrored": printed once, with the words on it, not two copies.
    pub mirrored_pair: bool,
    /// One entry per edge of `piece` (M3-T18): `Some` for an edge on a centre of the garment,
    /// `None` for the others. Empty (or all `None`): no centre, the piece prints as before.
    /// With a [`CentreKind::Fold`] edge the piece is half of the garment, laid on the fold of
    /// the fabric along [`CutLine::fold`].
    pub centre: &'a [Option<PrintCentre>],
    /// One entry per edge of `piece`, like `centre` (M3-T26b): `Some` for a free edge that
    /// is gathered, `None` for the others. Empty (or all `None`): the piece prints as before.
    /// The sides of seams that are gathered come from the seam table, not from here.
    pub gather: &'a [Option<PrintGather>],
}

/// Why a layout was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SheetError {
    /// The cutting line of the piece (index) has a point that is not a number, or is so
    /// far that boxes overflow.
    #[error("the cutting line of piece {0} is not finite")]
    NotFinite(u32),
    /// The piece (index) does not fit on one sheet of the paper, which does not tile.
    #[error("piece {0} does not fit on one sheet")]
    TooLarge(u32),
    /// The layout would need more than [`MAX_PAGES`] sheets.
    #[error("the layout needs too many sheets")]
    TooManyPages,
}

/// Buffers of [`layout`], kept from one call to the next.
#[derive(Debug, Clone, Default)]
pub struct SheetWorkspace {
    boxes: Vec<Option<[DVec2; 2]>>,
    order: Vec<u32>,
    cand: Vec<DVec2>,
    used: Vec<bool>,
    /// A0: the boxes as the candidate being tried lays the pieces, and how it turns them.
    eff: Vec<Option<[DVec2; 2]>>,
    turns: Vec<Turn>,
    fill: Fill,
    /// The orders of the fill so far.
    tried: Vec<u32>,
}

impl SheetWorkspace {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Lays the pieces out on the sheets of `paper`: `out.at[i]` is where piece `i` goes.
/// With no pieces the layout is empty, and so it is when every cutting line is.
///
/// - **Order.** Pieces on shelves, as D38 has it, by the box of their **cutting line**,
///   [`PIECE_GAP_MM`] apart, never turned on A4 (the grain stays up and down: half a turn as well
///   would save 2 sheets in 100), never
///   overlapping. Tallest first, then widest, then in the order given: the same pieces
///   in the same order give the same bytes. A piece that is a [`mirrored_pair`]
///   (`PrintPiece::mirrored_pair`) is one piece.
/// - **A4.** The pieces fill a strip of 3, 4 or 5 columns of sheets, the one that needs
///   fewest sheets (the narrowest if equal); a piece wider than the strip makes it as
///   wide as that piece. The sheets that have no piece on them are not printed, nor those
///   where the pieces only touch the overlap that a printed neighbour carries as well
///   ([`LINE_REACH_MM`] short of its edge). The sheets of a piece stay joined side to side,
///   never by a corner alone. A piece that is larger than a sheet is simply cut across
///   several.
/// - **Holes.** Then the same strips are filled again, and the A0 if the shelves take more than one,
///   with every piece where the others leave room, by its cutting line and not by its box
///   ([`fill`], in a few orders): that is taken only where it needs fewer sheets than the shelves. The
///   cutting lines are [`PIECE_GAP_MM`] apart all the same.
/// - **A0.** The same shelves, one sheet wide and as many sheets deep as needed; a piece
///   is on one sheet, never across two. A piece may be turned a quarter ([`Turn`], M3-T06)
///   if that takes fewer sheets: see [`Sheet::turn`]. A piece larger than a sheet of the printable
///   area, 821 x 1169 mm, is [`SheetError::TooLarge`]: take A4.
///
/// Every point of every cutting line is on at least one sheet of [`Sheet::pages`]. Does
/// not allocate once the buffers have grown.
///
/// # Errors
///
/// [`SheetError`]; `out` is then unspecified.
pub fn layout(
    pieces: &[PrintPiece<'_>],
    paper: Paper,
    ws: &mut SheetWorkspace,
    out: &mut Sheet,
) -> Result<(), SheetError> {
    layout_layers(&[Layer { pieces, shift: &[] }], paper, ws, out)
}

/// One size of a print of several sizes nested in each other (M5-T09, D111): its pieces, in
/// the order of the pieces of the first layer, and how far each is moved in its own frame to
/// lie on the piece of the first layer (`shift[i]` is added to every point of piece `i`; an
/// empty slice moves nothing).
#[derive(Debug, Clone, Copy)]
pub struct Layer<'a> {
    pub pieces: &'a [PrintPiece<'a>],
    pub shift: &'a [DVec2],
}

impl Layer<'_> {
    /// How far piece `i` is moved.
    pub fn shift(&self, i: usize) -> DVec2 {
        self.shift.get(i).copied().unwrap_or(DVec2::ZERO)
    }
}

/// [`layout`] of the pieces of several sizes laid one on the other (M5-T09): piece `i` takes
/// on the sheets the **union** of the boxes of piece `i` of every layer, moved by its shift,
/// and a sheet of an A4 grid is printed if the cutting line of any layer touches it. The
/// places and turns are those of the pieces of the first layer (`out.at` is as long as it);
/// a piece of another layer is at `out.at[i] + out.turn[i].apply(shift[i])`, turned alike.
/// A layer with fewer pieces than the first lacks the last ones; one with more has them
/// ignored. With one layer and no shift it is [`layout`], number for number.
///
/// # Errors
///
/// [`SheetError`], as [`layout`]; a point that is not a number in any layer names its piece.
pub fn layout_layers(
    layers: &[Layer<'_>],
    paper: Paper,
    ws: &mut SheetWorkspace,
    out: &mut Sheet,
) -> Result<(), SheetError> {
    let count = layers.first().map_or(0, |l| l.pieces.len());
    out.paper = paper;
    out.size_mm = DVec2::ZERO;
    out.rows = 0;
    out.cols = 0;
    out.pages.clear();
    out.at.clear();
    out.at.resize(count, DVec2::ZERO);
    out.turn.clear();
    out.turn.resize(count, Turn::None);
    // The boxes, from the points, and the order of the shelves.
    ws.boxes.clear();
    ws.order.clear();
    for i in 0..count {
        let index = u32::try_from(i).map_err(|_| SheetError::TooManyPages)?;
        let mut union: Option<[DVec2; 2]> = None;
        for layer in layers {
            let Some(piece) = layer.pieces.get(i) else {
                continue;
            };
            let points = &piece.cut_line.points;
            if points.iter().any(|p| !p.is_finite()) {
                return Err(SheetError::NotFinite(index));
            }
            let b = points.first().map(|&first| {
                points
                    .iter()
                    .fold([first, first], |b, &p| [b[0].min(p), b[1].max(p)])
            });
            if b.is_some_and(|b| !(b[1] - b[0]).is_finite()) {
                return Err(SheetError::NotFinite(index));
            }
            // A shift only where there is one: the one layer of `layout` adds nothing.
            let b = match (b, layer.shift.get(i)) {
                (Some(b), Some(&s)) => Some([b[0] + s, b[1] + s]),
                (b, _) => b,
            };
            union = match (union, b) {
                (Some(u), Some(b)) => Some([u[0].min(b[0]), u[1].max(b[1])]),
                (u, b) => u.or(b),
            };
        }
        if union.is_some_and(|b| !(b[1] - b[0]).is_finite()) {
            return Err(SheetError::NotFinite(index));
        }
        ws.boxes.push(union);
        if union.is_some() {
            ws.order.push(index);
        }
    }
    sort_order(&ws.boxes, &mut ws.order);
    if ws.order.is_empty() {
        return Ok(());
    }
    match paper {
        Paper::A0 => {
            layout_a0(ws, out)?;
            fill_a0(layers, ws, out);
            Ok(())
        }
        Paper::A4Tiled => layout_a4(layers, count, ws, out),
    }
}

/// Tallest first, then widest, then in the order given.
fn sort_order(boxes: &[Option<[DVec2; 2]>], order: &mut [u32]) {
    let size = |i: u32| boxes[i as usize].map_or(DVec2::ZERO, |b| b[1] - b[0]);
    order.sort_unstable_by(|&a, &b| {
        let (sa, sb) = (size(a), size(b));
        sb.y.total_cmp(&sa.y)
            .then(sb.x.total_cmp(&sa.x))
            .then(a.cmp(&b))
    });
}

/// Writes into `out` the items of `order` with every one on the fold first on its shelf, and beside
/// it those that fit there, in the order given; then the rest. In the order by height alone a
/// piece a little taller than one on the fold takes a shelf before it, and the room beside the
/// fold is lost: front and back of a bodice took two lengths for one. `false` with none on the
/// fold: the order is the same.
fn beside_folds(
    boxes: &[Option<[DVec2; 2]>],
    on_fold: &[bool],
    order: &[u32],
    limit: f64,
    out: &mut Vec<u32>,
) -> bool {
    out.clear();
    let is_fold = |i: u32| on_fold.get(i as usize).copied().unwrap_or(false);
    let wide = |i: u32| boxes[i as usize].map_or(0.0, |b| b[1].x - b[0].x);
    for &fold in order.iter().filter(|&&i| is_fold(i)) {
        out.push(fold);
        let mut x = wide(fold) + PIECE_GAP_MM;
        for &i in order.iter().filter(|&&i| !is_fold(i)) {
            if x + wide(i) + EDGE_PAD_MM <= limit && !out.contains(&i) {
                out.push(i);
                x += wide(i) + PIECE_GAP_MM;
            }
        }
    }
    if out.is_empty() {
        return false;
    }
    for &i in order {
        if !out.contains(&i) {
            out.push(i);
        }
    }
    true
}

/// Shelves in a strip `limit` wide (mm, from the origin of the plane) that is `page_h`
/// high if the sheets are one over the other. Fills `at`; returns the extent in the plane
/// and the number of the last page.
///
/// `on_fold[i]` (M5-T11, the fabric): item `i` starts a shelf of its own and lies at
/// `x = 0`, against the left edge of the strip, with no pad: there the fabric is folded.
/// An empty slice, as the sheets give: no item is.
fn pack(
    boxes: &[Option<[DVec2; 2]>],
    on_fold: &[bool],
    order: &[u32],
    limit: f64,
    page_h: Option<f64>,
    at: &mut [DVec2],
) -> Result<(DVec2, usize), SheetError> {
    at.fill(DVec2::ZERO);
    let (mut x, mut y, mut shelf) = (EDGE_PAD_MM, EDGE_PAD_MM, 0.0_f64);
    let mut page = 0_usize;
    let mut extent = DVec2::ZERO;
    for &i in order {
        let Some(b) = boxes[i as usize] else { continue };
        let room = b[1] - b[0];
        let fold = on_fold.get(i as usize).copied().unwrap_or(false);
        if x > EDGE_PAD_MM && (fold || x + room.x + EDGE_PAD_MM > limit) {
            y += shelf + PIECE_GAP_MM;
            x = EDGE_PAD_MM;
            shelf = 0.0;
        }
        if let Some(h) = page_h {
            #[allow(clippy::cast_precision_loss)]
            let top = page as f64 * h;
            if y + room.y + EDGE_PAD_MM > top + h && y > top + EDGE_PAD_MM {
                page += 1;
                y = top + h + EDGE_PAD_MM;
                x = EDGE_PAD_MM;
                shelf = 0.0;
            }
            #[allow(clippy::cast_precision_loss)]
            let bottom = (page + 1) as f64 * h;
            if y + room.y + EDGE_PAD_MM > bottom || x + room.x + EDGE_PAD_MM > limit {
                return Err(SheetError::TooLarge(i));
            }
        }
        if fold {
            x = 0.0;
        }
        at[i as usize] = DVec2::new(x, y) - b[0];
        x += room.x + PIECE_GAP_MM;
        shelf = shelf.max(room.y);
        extent = extent.max(DVec2::new(
            x - PIECE_GAP_MM + EDGE_PAD_MM,
            y + room.y + EDGE_PAD_MM,
        ));
    }
    if !extent.is_finite() {
        return Err(SheetError::NotFinite(order.first().copied().unwrap_or(0)));
    }
    Ok((extent, page))
}

/// How many strategies of turning [`layout_a0`] tries.
const TURN_STRATEGIES: usize = 5;

/// Whether strategy `k` turns a piece of this size (its box in its own frame). 0: none
/// (what A4 does, and A0 did until M3); 1: lie down the tall ones; 2: all; 3: stand up the
/// wide ones; 4: only those that do not fit as they are.
fn turns(k: usize, room: DVec2, printable: DVec2) -> Turn {
    let yes = match k {
        1 => room.y > room.x,
        2 => true,
        3 => room.x > room.y,
        4 => room.x + 2.0 * EDGE_PAD_MM > printable.x || room.y + 2.0 * EDGE_PAD_MM > printable.y,
        _ => false,
    };
    if yes { Turn::Quarter } else { Turn::None }
}

/// A0: shelves on sheets one over the other. It tries the shelves with no piece turned,
/// then with the turns of [`turns`]; the arrangement with fewest sheets wins, on a tie the
/// first tried, so the one with no turns. A piece turned is only ever turned a quarter.
fn layout_a0(ws: &mut SheetWorkspace, out: &mut Sheet) -> Result<(), SheetError> {
    let printable = Paper::A0.printable_mm();
    let mut best: Option<(usize, usize)> = None;
    let mut failure = None;
    for k in 0..TURN_STRATEGIES {
        fill_turns(ws, k, printable);
        if k > 0 && ws.turns.iter().all(|&t| t == Turn::None) {
            continue;
        }
        sort_order(&ws.eff, &mut ws.order);
        ws.cand.clear();
        ws.cand.resize(ws.boxes.len(), DVec2::ZERO);
        match pack(
            &ws.eff,
            &[],
            &ws.order,
            printable.x,
            Some(printable.y),
            &mut ws.cand,
        ) {
            Ok((_, last)) => {
                if best.is_none_or(|(n, _)| last + 1 < n) {
                    best = Some((last + 1, k));
                }
            }
            Err(e) => {
                failure.get_or_insert(e);
            }
        }
    }
    let Some((count, k)) = best else {
        // The piece named is one that fits in neither way, if there is one.
        let fits = |room: DVec2| {
            room.x + 2.0 * EDGE_PAD_MM <= printable.x && room.y + 2.0 * EDGE_PAD_MM <= printable.y
        };
        let none = ws.boxes.iter().position(|b| {
            b.is_some_and(|b| {
                let room = b[1] - b[0];
                !fits(room) && !fits(DVec2::new(room.y, room.x))
            })
        });
        return Err(match none.map(u32::try_from) {
            Some(Ok(i)) => SheetError::TooLarge(i),
            _ => failure.unwrap_or(SheetError::TooManyPages),
        });
    };
    if count > MAX_PAGES {
        return Err(SheetError::TooManyPages);
    }
    fill_turns(ws, k, printable);
    sort_order(&ws.eff, &mut ws.order);
    pack(
        &ws.eff,
        &[],
        &ws.order,
        printable.x,
        Some(printable.y),
        &mut out.at,
    )?;
    out.turn.clone_from(&ws.turns);
    for row in 0..count {
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        let top = row as f64 * printable.y;
        out.pages.push(PageRect {
            row: u32::try_from(row).map_err(|_| SheetError::TooManyPages)?,
            col: 0,
            min: DVec2::new(0.0, top),
            max: DVec2::new(printable.x, top + printable.y),
        });
    }
    out.rows = u32::try_from(count).map_err(|_| SheetError::TooManyPages)?;
    out.cols = 1;
    #[allow(clippy::cast_precision_loss)]
    {
        out.size_mm = DVec2::new(printable.x, count as f64 * printable.y);
    }
    Ok(())
}

/// The orders [`fill`] tries: by height, by area, by the longer side, by width; then each with the
/// first two of every pair swapped, and with those of every pair from the second on.
const FILL_ORDERS: usize = 12;

/// Puts `order` in order `k` of the fill, the largest first, then as given; `false` if it is one of
/// those `tried`, one after the other.
fn fill_order(
    k: usize,
    boxes: &[Option<[DVec2; 2]>],
    order: &mut [u32],
    tried: &mut Vec<u32>,
) -> bool {
    let size = |i: u32| {
        let s = boxes[i as usize].map_or(DVec2::ZERO, |b| b[1] - b[0]);
        match k % 4 {
            0 => s.y,
            1 => s.x * s.y,
            2 => s.max_element(),
            _ => s.x,
        }
    };
    order.sort_unstable_by(|&a, &b| size(b).total_cmp(&size(a)).then(a.cmp(&b)));
    if let Some(first) = (k / 4).checked_sub(1) {
        let rest = order.get_mut(first..).unwrap_or(&mut []);
        for pair in rest.as_chunks_mut::<2>().0 {
            pair.swap(0, 1);
        }
    }
    let new = tried.chunks_exact(order.len()).all(|t| *t != *order);
    if new {
        tried.extend_from_slice(order);
    }
    new
}

/// The pieces of `out` in the holes of each other, if that takes fewer sheets.
fn fill_a0(layers: &[Layer<'_>], ws: &mut SheetWorkspace, out: &mut Sheet) {
    let printable = Paper::A0.printable_mm();
    if out.pages.len() < 2 || !ws.fill.read(layers, &ws.boxes, printable.x, true) {
        return;
    }
    ws.tried.clear();
    for k in 0..FILL_ORDERS {
        if !fill_order(k, &ws.boxes, &mut ws.order, &mut ws.tried) {
            continue;
        }
        let most = out.pages.len();
        ws.cand.resize(ws.boxes.len(), DVec2::ZERO);
        let count = ws
            .fill
            .sheets(&ws.boxes, &ws.order, most, &mut ws.cand, &mut ws.turns);
        if let Some(count) = count {
            std::mem::swap(&mut ws.cand, &mut out.at);
            std::mem::swap(&mut ws.turns, &mut out.turn);
            ws.turns.resize(ws.boxes.len(), Turn::None);
            out.pages.truncate(count);
            out.rows = out.pages.last().map_or(0, |p| p.row + 1);
            out.size_mm.y = f64::from(out.rows) * printable.y;
            if count == 1 {
                break;
            }
        }
    }
}

/// Sets `ws.turns` and `ws.eff` (the boxes after the turns) for strategy `k`.
fn fill_turns(ws: &mut SheetWorkspace, k: usize, printable: DVec2) {
    ws.turns.clear();
    ws.eff.clear();
    for b in &ws.boxes {
        let turn = b.map_or(Turn::None, |b| turns(k, b[1] - b[0], printable));
        ws.turns.push(turn);
        ws.eff.push(b.map(|b| turn.apply_box(b)));
    }
}

/// Sheets a grid needs to cover `extent` mm: one printable length, then one step each.
fn tiles(extent: f64, printable: f64, step: f64) -> Option<usize> {
    #[allow(clippy::cast_precision_loss)]
    let most = MAX_PAGES as f64;
    if extent <= 0.0 {
        return Some(0);
    }
    let more = ((extent - printable).max(0.0) / step).ceil();
    if !more.is_finite() || more > most {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(1 + more as usize)
}

fn layout_a4(
    layers: &[Layer<'_>],
    count: usize,
    ws: &mut SheetWorkspace,
    out: &mut Sheet,
) -> Result<(), SheetError> {
    let paper = Paper::A4Tiled;
    let (printable, step) = (paper.printable_mm(), paper.step_mm());
    let widest = ws
        .order
        .iter()
        .filter_map(|&i| ws.boxes[i as usize])
        .map(|b| b[1].x - b[0].x)
        .fold(0.0_f64, f64::max);
    let limit = |columns: u32| {
        let strip = printable.x + f64::from(columns - 1) * step.x;
        strip.max(widest + 2.0 * EDGE_PAD_MM)
    };
    let mut best: Option<(usize, usize, usize)> = None;
    for columns in A4_COLUMNS[0]..=A4_COLUMNS[1] {
        ws.cand.clear();
        ws.cand.resize(count, DVec2::ZERO);
        let limit = limit(columns);
        let (extent, _) = pack(&ws.boxes, &[], &ws.order, limit, None, &mut ws.cand)?;
        keep_a4(layers, extent, ws, &mut best, out)?;
    }
    // The same strips, the pieces in the holes of each other.
    if ws.fill.read(layers, &ws.boxes, limit(A4_COLUMNS[1]), false) {
        ws.tried.clear();
        for k in 0..FILL_ORDERS {
            if !fill_order(k, &ws.boxes, &mut ws.order, &mut ws.tried) {
                continue;
            }
            let mut before = 0.0;
            for columns in A4_COLUMNS[0]..=A4_COLUMNS[1] {
                let limit = limit(columns);
                // A wide piece makes them the same.
                if limit <= before {
                    continue;
                }
                before = limit;
                let Some(cols) = tiles(limit, printable.x, step.x) else {
                    continue;
                };
                let most = best.map_or(MAX_PAGES, |(n, ..)| n - 1);
                let (boxes, order) = (&ws.boxes, &ws.order);
                let laid = ws
                    .fill
                    .strip(boxes, order, (cols, limit), most, &mut ws.cand);
                if laid.is_none() {
                    continue;
                }
                let ends = ws.boxes.iter().zip(&ws.cand);
                let ends = ends.filter_map(|(b, &at)| Some((*b)?[1] + at));
                let extent = ends.fold(DVec2::ZERO, DVec2::max) + DVec2::splat(EDGE_PAD_MM);
                keep_a4(layers, extent, ws, &mut best, out)?;
            }
        }
    }
    if let Some((_, rows, cols)) = best {
        out.rows = u32::try_from(rows).map_err(|_| SheetError::TooManyPages)?;
        out.cols = u32::try_from(cols).map_err(|_| SheetError::TooManyPages)?;
        #[allow(clippy::cast_precision_loss)]
        {
            out.size_mm = DVec2::new(
                printable.x + (cols - 1) as f64 * step.x,
                printable.y + (rows - 1) as f64 * step.y,
            );
        }
    }
    Ok(())
}

/// Puts the places `ws.cand`, that take `extent`, into `out` if they need fewer sheets than the
/// `best`: how many, and the rows and the columns of the grid. On a tie the first stays.
fn keep_a4(
    layers: &[Layer<'_>],
    extent: DVec2,
    ws: &mut SheetWorkspace,
    best: &mut Option<(usize, usize, usize)>,
    out: &mut Sheet,
) -> Result<(), SheetError> {
    let paper = Paper::A4Tiled;
    let (printable, step) = (paper.printable_mm(), paper.step_mm());
    let rows = tiles(extent.y, printable.y, step.y).ok_or(SheetError::TooManyPages)?;
    let cols = tiles(extent.x, printable.x, step.x).ok_or(SheetError::TooManyPages)?;
    if rows * cols > MAX_PAGES {
        return Err(SheetError::TooManyPages);
    }
    ws.used.clear();
    ws.used.resize(rows * cols, false);
    mark(layers, &ws.boxes, &ws.cand, (rows, cols), &mut ws.used);
    drop_repeats(layers, &ws.boxes, &ws.cand, (rows, cols), &mut ws.used);
    let count = ws.used.iter().filter(|&&u| u).count();
    if best.is_none_or(|(n, _, _)| count < n) {
        *best = Some((count, rows, cols));
        ws.cand.resize(ws.boxes.len(), DVec2::ZERO);
        std::mem::swap(&mut ws.cand, &mut out.at);
        ws.cand.resize(ws.boxes.len(), DVec2::ZERO);
        out.pages.clear();
        for row in 0..rows {
            for col in 0..cols {
                if ws.used[row * cols + col] {
                    out.pages.push(page_rect(row, col, printable, step));
                }
            }
        }
    }
    Ok(())
}

fn page_rect(row: usize, col: usize, printable: DVec2, step: DVec2) -> PageRect {
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    let min = DVec2::new(col as f64 * step.x, row as f64 * step.y);
    #[allow(clippy::cast_possible_truncation)]
    PageRect {
        row: row as u32,
        col: col as u32,
        min,
        max: min + printable,
    }
}

/// Marks in `used` (row after row) the sheets each piece, placed at `at`, touches: the
/// cutting line of any of its layers, moved by its shift.
fn mark(
    layers: &[Layer<'_>],
    boxes: &[Option<[DVec2; 2]>],
    at: &[DVec2],
    (rows, cols): (usize, usize),
    used: &mut [bool],
) {
    let paper = Paper::A4Tiled;
    let (printable, step) = (paper.printable_mm(), paper.step_mm());
    // The sheets whose box meets the box of the piece: `k * step <= max` and
    // `k * step + printable >= min`.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let range = |lo: f64, hi: f64, step: f64, printable: f64, n: usize| {
        let first = ((lo - printable) / step).ceil().max(0.0) as usize;
        let last = ((hi / step).floor().max(0.0) as usize).min(n.saturating_sub(1));
        first..=last
    };
    for (i, &b) in boxes.iter().enumerate() {
        let Some(b) = b else { continue };
        let b = [b[0] + at[i], b[1] + at[i]];
        for row in range(b[0].y, b[1].y, step.y, printable.y, rows) {
            for col in range(b[0].x, b[1].x, step.x, printable.x, cols) {
                if used[row * cols + col] {
                    continue;
                }
                let rect = page_rect(row, col, printable, step);
                let touched = piece_touches(layers, boxes, at, i, [rect.min, rect.max]);
                if touched {
                    used[row * cols + col] = true;
                }
            }
        }
    }
}

/// Whether piece `i`, placed at `at`, has a point in the rectangle `rect` of the plane: the
/// cutting line of any of its layers, moved by its shift, meets it or goes round it.
fn piece_touches(
    layers: &[Layer<'_>],
    boxes: &[Option<[DVec2; 2]>],
    at: &[DVec2],
    i: usize,
    rect: [DVec2; 2],
) -> bool {
    let (min, max) = (rect[0] - at[i], rect[1] - at[i]);
    if !boxes[i].is_some_and(|b| b[0].cmple(max).all() && b[1].cmpge(min).all()) {
        return false;
    }
    layers.iter().any(|layer| {
        layer.pieces.get(i).is_some_and(|piece| {
            // As `layout` does it with one layer: no shift, nothing subtracted.
            let s = layer.shift.get(i).copied().unwrap_or(DVec2::ZERO);
            touches(&piece.cut_line.points, min - s, max - s)
        })
    })
}

/// Takes out of `used` the sheets where all there is of the pieces is also on the sheets
/// beside them, in the overlap: nothing would be lost with them.
///
/// One sheet at a time, from the last, against the sheets that are still there. What is on
/// the sheet left out is on one that stays, and if that one is left out later, all it has is
/// on others again: two sheets are never left out each because of the other. Only the
/// neighbours on the four sides count. If the pieces pass through the corner that two of
/// them share, they are taped together by the sheet across that corner: it has to be there.
fn drop_repeats(
    layers: &[Layer<'_>],
    boxes: &[Option<[DVec2; 2]>],
    at: &[DVec2],
    (rows, cols): (usize, usize),
    used: &mut [bool],
) {
    let paper = Paper::A4Tiled;
    let (printable, step) = (paper.printable_mm(), paper.step_mm());
    let any =
        |rect: [DVec2; 2]| (0..boxes.len()).any(|i| piece_touches(layers, boxes, at, i, rect));
    let reach = if layers.len() > 1 {
        NUMBER_REACH_MM
    } else {
        LINE_REACH_MM
    };
    let covered = DVec2::splat(paper.overlap_mm() - reach);
    for index in (0..used.len()).rev() {
        if !used[index] {
            continue;
        }
        let (row, col) = (index / cols, index % cols);
        let is_used = |r: Option<usize>, c: Option<usize>| match (r, c) {
            (Some(r), Some(c)) => r < rows && c < cols && used[r * cols + c],
            _ => false,
        };
        // Before and after this sheet along an axis.
        let (r, c) = (
            [row.checked_sub(1), Some(row + 1)],
            [col.checked_sub(1), Some(col + 1)],
        );
        let beside = c.map(|c| is_used(Some(row), c));
        let over = r.map(|r| is_used(r, Some(col)));
        let page = page_rect(row, col, printable, step);
        // What of the sheet no neighbour has.
        let side = |yes: bool, by: f64| if yes { by } else { 0.0 };
        let own = [
            page.min + DVec2::new(side(beside[0], covered.x), side(over[0], covered.y)),
            page.max - DVec2::new(side(beside[1], covered.x), side(over[1], covered.y)),
        ];
        if any(own) {
            continue;
        }
        let corner_held = (0..4).all(|k| {
            let (x, y) = (k % 2, k / 2);
            if !(beside[x] && over[y]) || is_used(r[y], c[x]) {
                return true;
            }
            let overlap = DVec2::splat(paper.overlap_mm());
            let low = DVec2::new(
                if x == 0 {
                    page.min.x
                } else {
                    page.max.x - overlap.x
                },
                if y == 0 {
                    page.min.y
                } else {
                    page.max.y - overlap.y
                },
            );
            !any([low, low + overlap])
        });
        if corner_held {
            used[index] = false;
        }
    }
}

/// Whether the polygon `ring` (closed or not) and the rectangle `min..=max` have a point
/// in common: the rectangle meets the line or is inside it. The line is the cutting line,
/// so a sheet entirely inside a piece counts: there is paper to cut there. Exact where it
/// decides (`orient2d`).
fn touches(ring: &[DVec2], min: DVec2, max: DVec2) -> bool {
    let corners = [min, DVec2::new(max.x, min.y), max, DVec2::new(min.x, max.y)];
    let inside = |p: DVec2| p.cmpge(min).all() && p.cmple(max).all();
    let n = ring.len();
    for (k, &a) in ring.iter().enumerate() {
        let b = ring[(k + 1) % n];
        if inside(a) || inside(b) {
            return true;
        }
        // The segment and the rectangle overlap in both axes, and the line through the
        // segment does not leave all the corners on one side: they meet.
        if a.min(b).cmpgt(max).any() || a.max(b).cmplt(min).any() {
            continue;
        }
        let side = corners.map(|c| orient2d(a, b, c));
        if !(side.iter().all(|&s| s > 0.0) || side.iter().all(|&s| s < 0.0)) {
            return true;
        }
    }
    // No line enters the rectangle: it is inside or outside. Even-odd from a corner.
    let q = min;
    let mut odd = false;
    for (k, &a) in ring.iter().enumerate() {
        let b = ring[(k + 1) % n];
        if (a.y <= q.y) != (b.y <= q.y) {
            let o = orient2d(a, b, q);
            if (b.y > a.y) == (o > 0.0) && o != 0.0 {
                odd = !odd;
            }
        }
    }
    odd
}

// ---------------------------------------------------------------------------------------
// The fabric to buy (M5-T11, D113)
// ---------------------------------------------------------------------------------------

/// Width of the fabric the pattern view counts with, mm (D113): 140 cm, the common width of
/// a cotton for toiles.
pub const FABRIC_WIDTH_MM: f64 = 1400.0;
/// Space left along a selvedge of the fabric, mm: a selvedge is 10 to 15 mm of tighter weave
/// that is not cut into (M3 of the review of M5).
pub const FABRIC_SELVEDGE_MM: f64 = 15.0;
/// The margin added to the length laid out, before it is rounded to the 10 cm: this share of
/// it, and at least [`FABRIC_MARGIN_MIN_MM`]. A cotton washed before cutting shrinks by 3 to
/// 5 %, and the cut of the shop is not square (M3 of the review of M5).
pub const FABRIC_MARGIN_SHARE: f64 = 0.05;
/// The least margin, mm. See [`FABRIC_MARGIN_SHARE`].
pub const FABRIC_MARGIN_MIN_MM: f64 = 100.0;

/// A fold of a piece whose two ends are this far apart across the grain, mm, or less, is
/// along the grain: the piece goes on the fold of the fabric. Over a fold of 600 mm it is a
/// grain off by less than a twentieth of a degree.
pub const FOLD_UPRIGHT_TOL_MM: f64 = 0.5;

/// How much fabric a garment takes. See [`fabric_need`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FabricNeed {
    /// Length of fabric to buy, mm: as laid out, strips included, plus
    /// [`FabricNeed::margin_mm`]; not rounded. Whoever shows it rounds it up (the pattern view to
    /// the 10 cm: "1,3 m").
    pub length_mm: f64,
    /// Of `length_mm`, the stretch that is cut folded in two, from the start of the fabric;
    /// the rest is cut open, in one layer. All of it for a garment without pieces cut once whose
    /// pieces fit on half the width (the margin included).
    pub folded_mm: f64,
    /// The margin in `length_mm` ([`FABRIC_MARGIN_SHARE`], [`FABRIC_MARGIN_MIN_MM`]); 0
    /// without pieces.
    pub margin_mm: f64,
    /// Some piece that may lie either way is laid across the fabric
    /// ([`FabricPlacement::turn`]).
    pub across: bool,
    /// Of `length_mm`, what is not folded is only for those: every other piece is cut folded.
    pub open_only_across: bool,
    /// Of `length_mm`, what only the strips take, mm: 0 if they fit on what the pieces leave.
    pub strips_mm: f64,
}

/// Why the fabric was not counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FabricError {
    /// The cutting line of the piece (index) has a point that is not a number, or is so
    /// far that boxes overflow.
    #[error("the cutting line of piece {0} is not finite")]
    NotFinite(u32),
    /// The piece (index) is wider than the fabric even laid open, grain along the length.
    #[error("piece {0} is wider than the fabric")]
    TooWide(u32),
    /// The width given is not a number, or leaves no room once the edges are left out.
    #[error("the width of the fabric is not usable")]
    BadWidth,
}

/// Where one copy of a piece lies on the fabric. See [`fabric_need`] and
/// [`FabricPlacement::apply`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FabricPlacement {
    /// Index of the piece in the slice given to [`fabric_need`].
    pub piece: u32,
    /// Where the origin of the frame of the piece goes, after the flip.
    pub at: DVec2,
    /// The paper is laid face down: a point `p` of the piece is at `(-p.x, p.y)` before
    /// adding `at`. The grain stays along the length; only left and right swap.
    pub flipped: bool,
    /// In the folded stretch: the paper lies on two layers and one cut gives two pieces,
    /// mirrored ([`FabricNeed::folded_mm`]).
    pub folded: bool,
    /// The piece is on the fold ([`CutLine::fold`]) and lies with that stretch at `x = 0`,
    /// on the fold of the fabric (in the folded stretch); or, in the open stretch, it is
    /// laid **opened**: the cutting line together with its mirror image across the fold.
    pub on_fold: bool,
    /// Laid across the fabric, a quarter turn ([`Turn::Quarter`], before the flip): only for
    /// the pieces [`fabric_need_either_way`] is told may be.
    pub turn: Turn,
}

impl FabricPlacement {
    /// Point `p` of the frame of the piece on the fabric. For a piece laid opened, the
    /// other half is the mirror image of `p` across [`CutLine::fold`], placed by the same
    /// call.
    pub fn apply(&self, p: DVec2) -> DVec2 {
        let p = self.turn.apply(p);
        let p = if self.flipped {
            DVec2::new(-p.x, p.y)
        } else {
            p
        };
        self.at + p
    }
}

/// The layout on the fabric, and the buffers of [`fabric_need`], kept from one call to the
/// next.
///
/// The **plane** of the fabric: x across, from the fold (`x = 0`) to the selvedges in the
/// folded stretch, from one selvedge to the other in the open one; y along the length,
/// from where the fabric starts, down. The grain runs along y, as it does on the pieces.
#[derive(Debug, Clone, Default)]
pub struct FabricLayout {
    /// Every copy laid, folded stretch first.
    pub placed: Vec<FabricPlacement>,
    /// The box each copy takes, in the plane: as long as `placed`.
    pub boxes: Vec<[DVec2; 2]>,
    /// The strips, on the fabric opened out ([`crate::strips`]): x from one selvedge to the other
    /// in the folded stretch too.
    pub strips: Vec<StripPlacement>,
    strip_work: StripWork,
    /// Work: the boxes of the items in their own frame, after the flip or the opening.
    items: Vec<Option<[DVec2; 2]>>,
    fold: Vec<bool>,
    order: Vec<u32>,
    beside: Vec<u32>,
    at: Vec<DVec2>,
}

impl FabricLayout {
    pub fn new() -> Self {
        Self::default()
    }
}

/// The box of a ring of points; `None` for no points; `Err` for a point that is not finite,
/// or a box that overflows.
fn ring_box(points: &[DVec2]) -> Result<Option<[DVec2; 2]>, ()> {
    if points.iter().any(|p| !p.is_finite()) {
        return Err(());
    }
    let b = points.first().map(|&first| {
        points
            .iter()
            .fold([first, first], |b, &p| [b[0].min(p), b[1].max(p)])
    });
    if b.is_some_and(|b| !(b[1] - b[0]).is_finite()) {
        return Err(());
    }
    Ok(b)
}

/// `p` mirrored across the line through `a` and `b`: `a + 2 proj - (p - a)`, with `proj` the
/// projection of `p - a` on the line. `a == b`: `p`.
pub(crate) fn mirror_across([start, end]: [DVec2; 2], p: DVec2) -> DVec2 {
    let along = end - start;
    let len2 = along.length_squared();
    if len2 == 0.0 {
        return p;
    }
    let rel = p - start;
    start + 2.0 * along * (rel.dot(along) / len2) - rel
}

/// The box `b` with the paper face down: `x` negated.
fn flip_box(b: [DVec2; 2]) -> [DVec2; 2] {
    [DVec2::new(-b[1].x, b[0].y), DVec2::new(-b[0].x, b[1].y)]
}

/// The box `b` a quarter turned ([`Turn::Quarter`]).
fn turn_box(b: [DVec2; 2]) -> [DVec2; 2] {
    [DVec2::new(-b[1].y, b[0].x), DVec2::new(-b[0].y, b[1].x)]
}

/// Whether a piece with the cutting line `cut` can lie across fabric `width_mm` wide, its
/// grain from selvedge to selvedge: it is not on a fold, and it is not longer than the
/// fabric is wide.
pub fn fits_across(cut: &CutLine, width_mm: f64) -> bool {
    let long = cut.bbox[1].y - cut.bbox[0].y;
    cut.fold.is_none() && long.is_finite() && long + 2.0 * FABRIC_SELVEDGE_MM <= width_mm
}

/// How a piece is laid on the fabric: its box in its own frame once flipped (or opened),
/// whether it is flipped, whether it is on the fold, how many times. See [`lay`].
struct Laid {
    b: [DVec2; 2],
    flipped: bool,
    on_fold: bool,
    count: u32,
}

/// How piece `index` is laid in the folded stretch (`open` false) or in the open one, on
/// fabric `width_mm` wide; `None`: not in that stretch, or no cutting line. The rules of
/// [`fabric_need`].
fn lay(
    piece: &PrintPiece<'_>,
    index: u32,
    width_mm: f64,
    open: bool,
    turned: bool,
) -> Result<Option<Laid>, FabricError> {
    let half = width_mm / 2.0;
    let cut = piece.cut_line;
    let Some(b) = ring_box(&cut.points).map_err(|()| FabricError::NotFinite(index))? else {
        return Ok(None);
    };
    let b = if turned { turn_box(b) } else { b };
    // On the fold, along the grain: flipped so that the fold is on the left.
    let upright = cut
        .fold
        .filter(|f| (f[1].x - f[0].x).abs() <= FOLD_UPRIGHT_TOL_MM);
    // As the print says it: on the fold, one; a pair, or a piece sewn to its mirrored
    // copy, two; else one.
    let twin = piece
        .centre
        .iter()
        .any(|c| c.is_some_and(|c| c.kind == CentreKind::Seam));
    let pair = cut.fold.is_none() && (piece.mirrored_pair || twin);
    // From the fold an edge pad, from the selvedges [`FABRIC_SELVEDGE_MM`].
    let folded = match (cut.fold, upright) {
        // Of a piece cut once the folded fabric would give two.
        (None, _) if !pair => None,
        (None, _) => (b[1].x - b[0].x + EDGE_PAD_MM + FABRIC_SELVEDGE_MM <= half).then_some(Laid {
            b,
            flipped: false,
            on_fold: false,
            count: 1,
        }),
        (Some(_), Some(f)) => {
            let x = f64::midpoint(f[0].x, f[1].x);
            let flipped = (x - b[0].x).abs() > (b[1].x - x).abs();
            let fb = if flipped { flip_box(b) } else { b };
            (fb[1].x - fb[0].x + FABRIC_SELVEDGE_MM <= half).then_some(Laid {
                b: fb,
                flipped,
                on_fold: true,
                count: 1,
            })
        }
        (Some(_), None) => None,
    };
    if !open || folded.is_some() {
        return Ok(folded.filter(|_| !open));
    }
    // Opened across its fold, or as it is.
    let ob = match cut.fold {
        Some(f) => cut.points.iter().fold(b, |ob, &p| {
            let q = mirror_across(f, p);
            [ob[0].min(q), ob[1].max(q)]
        }),
        None => b,
    };
    if !(ob[1] - ob[0]).is_finite() {
        return Err(FabricError::NotFinite(index));
    }
    if ob[1].x - ob[0].x + 2.0 * FABRIC_SELVEDGE_MM > width_mm {
        return Err(FabricError::TooWide(index));
    }
    Ok(Some(Laid {
        b: ob,
        flipped: false,
        on_fold: cut.fold.is_some(),
        count: if pair { 2 } else { 1 },
    }))
}

/// How much fabric `width_mm` wide the pieces take: a layout that is not the best one but
/// that is real, with every piece as many times as it is cut. `out` gets the layout; the
/// length is in what is returned. With no pieces (or none with a cutting line), zero.
///
/// The rules, those of someone cutting at home (`docs/prova-tela.md`):
///
/// - **Grain fixed.** Every piece lies with its grain (y of its frame) along the length of
///   the fabric, never turned; a piece may be laid face down ([`FabricPlacement::flipped`]),
///   which on two layers, or for a piece on the fold, gives the same pieces.
/// - **First folded, then open.** The fabric is folded in two along its length, selvedge on
///   selvedge: `width_mm / 2` across, two layers. On it go the pieces that fit there, on the
///   shelves of the sheets ([`PIECE_GAP_MM`] apart, [`EDGE_PAD_MM`] from the fold and from
///   the ends, [`FABRIC_SELVEDGE_MM`] from the selvedges, tallest first): one cut gives two pieces, mirrored. So a piece "cut
///   two, one mirrored" (`mirrored_pair`) lies **once**.
/// - **Cut once, open.** A piece cut once that is on no fold goes on the open stretch, in one
///   layer: folded fabric would give two of it.
/// - **On the fold.** A piece with a fold ([`CutLine::fold`]) along the grain (within
///   [`FOLD_UPRIGHT_TOL_MM`]) is half of the piece: it lies once, with the fold at `x = 0`,
///   on the fold of the fabric, flipped if its fold is on its right, and starts a shelf of
///   its own; the others may lie beside it. The shelves are filled tallest first, and again with
///   the pieces on the fold first ([`beside_folds`]): the shorter of the two is kept. Opened, it is the whole piece. As in the print, the fold wins over
///   `mirrored_pair` ("Tagliare 1 sulla piega"); a piece sewn to its mirrored copy along the
///   centre ([`CentreKind::Seam`]) is a pair.
/// - **Too wide for half.** A piece that does not fit on half the width, and a piece whose
///   fold is not along the grain, go with those, after the folded stretch, on the fabric opened in one
///   layer, `width_mm` across: as many times as it is cut (a pair twice, the second face
///   down), and a piece on the fold once, **opened**: its cutting line with its mirror image
///   across the fold, one piece of paper the cutter traces twice.
///
/// The length is the folded stretch plus the open one, each from its first edge pad to its
/// last, plus a margin ([`FABRIC_MARGIN_SHARE`] of it, at least [`FABRIC_MARGIN_MIN_MM`]),
/// which goes to the folded stretch if all is folded, else to the open one. Seam allowances
/// are counted: what is laid is the cutting line. No two boxes overlap and
/// every box is within the width ([`FabricLayout::boxes`]).
///
/// Deterministic; does not allocate once the buffers of `out` have grown.
///
/// # Errors
///
/// [`FabricError`]; `out` is then unspecified.
pub fn fabric_need(
    pieces: &[PrintPiece<'_>],
    width_mm: f64,
    out: &mut FabricLayout,
) -> Result<FabricNeed, FabricError> {
    lay_all(pieces, pieces.len(), &[], width_mm, out)
}

/// [`fabric_need`] where the last `either_way` pieces may also lie across the fabric (a
/// waistband, which its interfacing keeps from stretching): they are tried all along it and
/// all across it, those that are not too long for that ([`fits_across`]), and the way that
/// takes less to buy is kept, in steps of [`FABRIC_STEP_MM`]; along if both take the same.
///
/// The `strips` are laid after the pieces, on what they leave of the fabric opened out and below
/// them ([`crate::strips`]). With neither, [`fabric_need`].
///
/// # Errors
///
/// As [`fabric_need`].
pub fn fabric_need_either_way(
    pieces: &[PrintPiece<'_>],
    either_way: usize,
    strips: &[Strip],
    width_mm: f64,
    out: &mut FabricLayout,
) -> Result<FabricNeed, FabricError> {
    let first = pieces.len().saturating_sub(either_way);
    let turns = |p: &PrintPiece<'_>| fits_across(p.cut_line, width_mm);
    if !pieces[first..].iter().any(turns) {
        return lay_all(pieces, pieces.len(), strips, width_mm, out);
    }
    let across = lay_all(pieces, first, strips, width_mm, out);
    let along = lay_all(pieces, pieces.len(), strips, width_mm, out);
    let less = match (&across, &along) {
        (Ok(a), Ok(b)) => fabric_steps(a.length_mm) < fabric_steps(b.length_mm),
        (across, along) => across.is_ok() && along.is_err(),
    };
    if less {
        // `out` has the other layout.
        lay_all(pieces, first, strips, width_mm, out)
    } else {
        along
    }
}

/// Fabric is bought, and said, by this much, mm.
pub const FABRIC_STEP_MM: f64 = 100.0;

/// `length_mm` in steps of [`FABRIC_STEP_MM`], rounded up; a hair over a step is not another.
pub fn fabric_steps(length_mm: f64) -> f64 {
    ((length_mm - 1e-6) / FABRIC_STEP_MM).ceil()
}

/// The layout of [`fabric_need`], the pieces from `turn_from` on laid across the fabric if
/// they fit.
fn lay_all(
    pieces: &[PrintPiece<'_>],
    turn_from: usize,
    strips: &[Strip],
    width_mm: f64,
    out: &mut FabricLayout,
) -> Result<FabricNeed, FabricError> {
    let half = width_mm / 2.0;
    if !(width_mm.is_finite() && half > 2.0 * FABRIC_SELVEDGE_MM) {
        return Err(FabricError::BadWidth);
    }
    // `pack` keeps an edge pad from either side: the rest of a selvedge comes off the width.
    let extra = FABRIC_SELVEDGE_MM - EDGE_PAD_MM;
    out.placed.clear();
    out.boxes.clear();
    out.strips.clear();
    out.items.clear();
    out.fold.clear();
    // The items, one per copy laid, folded first: `placed` holds what they are, `items`
    // their boxes in their own frame (after the flip), `fold` whether they lie on the fold.
    for open in [false, true] {
        for (i, piece) in pieces.iter().enumerate() {
            let index = u32::try_from(i).map_err(|_| FabricError::TooWide(u32::MAX))?;
            let turned = i >= turn_from && fits_across(piece.cut_line, width_mm);
            let Some(laid) = lay(piece, index, width_mm, open, turned)? else {
                continue;
            };
            for k in 0..laid.count {
                // In the open stretch the second of a pair lies face down.
                let again = open && k == 1 && !laid.on_fold;
                out.items
                    .push(Some(if again { flip_box(laid.b) } else { laid.b }));
                out.fold.push(laid.on_fold && !open);
                out.placed.push(FabricPlacement {
                    piece: index,
                    at: DVec2::ZERO,
                    flipped: laid.flipped ^ again,
                    folded: !open,
                    on_fold: laid.on_fold,
                    turn: if turned { Turn::Quarter } else { Turn::None },
                });
            }
        }
    }
    let first_open = out.placed.iter().position(|p| !p.folded);
    let split = first_open.unwrap_or(out.placed.len());
    out.at.clear();
    out.at.resize(out.placed.len(), DVec2::ZERO);
    let mut need = FabricNeed {
        across: out.placed.iter().any(|p| p.turn != Turn::None),
        open_only_across: split < out.placed.len()
            && out.placed[split..].iter().all(|p| p.turn != Turn::None),
        ..FabricNeed::default()
    };
    for (stretch, range, limit, left) in [
        (0, 0..split, half - extra, 0.0),
        (1, split..out.placed.len(), width_mm - 2.0 * extra, extra),
    ] {
        if range.is_empty() {
            continue;
        }
        out.order.clear();
        for i in range.clone() {
            out.order
                .push(u32::try_from(i).map_err(|_| FabricError::TooWide(u32::MAX))?);
        }
        sort_order(&out.items, &mut out.order);
        let not_finite = |_| FabricError::NotFinite(out.placed[range.start].piece);
        let (mut extent, _) = pack(&out.items, &out.fold, &out.order, limit, None, &mut out.at)
            .map_err(not_finite)?;
        if beside_folds(&out.items, &out.fold, &out.order, limit, &mut out.beside) {
            let (other, _) = pack(&out.items, &out.fold, &out.beside, limit, None, &mut out.at)
                .map_err(not_finite)?;
            if other.y < extent.y {
                extent = other;
            } else {
                pack(&out.items, &out.fold, &out.order, limit, None, &mut out.at)
                    .map_err(not_finite)?;
            }
        }
        // `pack` cleared the positions of the other stretch: write these now.
        for i in range {
            let b = out.items[i].unwrap_or([DVec2::ZERO; 2]);
            let at = out.at[i] + DVec2::new(left, need.length_mm);
            out.placed[i].at = at;
            out.boxes.push([b[0] + at, b[1] + at]);
        }
        if stretch == 0 {
            need.folded_mm = extent.y;
        }
        need.length_mm += extent.y;
    }
    if need.length_mm > 0.0 {
        let all_folded = need.folded_mm >= need.length_mm;
        need.strips_mm = lay_strips(pieces, strips, need.length_mm, width_mm, out)?;
        need.length_mm += need.strips_mm;
        need.margin_mm = (FABRIC_MARGIN_SHARE * need.length_mm).max(FABRIC_MARGIN_MIN_MM);
        need.length_mm += need.margin_mm;
        if all_folded {
            need.folded_mm = need.length_mm;
        }
    }
    Ok(need)
}

/// Lays `strips` on what the pieces of `out` leave of `laid_mm` of fabric, and below them; how
/// much longer the fabric gets. In parts only if that saves a step of [`FABRIC_STEP_MM`], or if the
/// fabric is too narrow for one length.
fn lay_strips(
    pieces: &[PrintPiece<'_>],
    strips: &[Strip],
    laid_mm: f64,
    width_mm: f64,
    out: &mut FabricLayout,
) -> Result<f64, FabricError> {
    if strips.is_empty() {
        return Ok(0.0);
    }
    let finite = |s: &Strip| s.long_mm.is_finite() && s.wide_mm.is_finite();
    if !strips.iter().all(finite) {
        return Err(FabricError::BadWidth);
    }
    let (half, work) = (width_mm / 2.0, &mut out.strip_work);
    let top = DVec2::new(0.0, EDGE_PAD_MM);
    work.start();
    for place in &out.placed {
        let cut = pieces[place.piece as usize].cut_line;
        let line = cut.points.iter().chain(cut.points.first());
        if place.folded {
            // Opened out, the folded stretch has the piece on either side of the fold.
            let half = DVec2::new(half, 0.0);
            work.piece(line.clone().map(|&p| place.apply(p) - top + half));
            let other = |p: DVec2| DVec2::new(-p.x, p.y) - top + half;
            work.piece(line.map(|&p| other(place.apply(p))));
            continue;
        }
        work.piece(line.clone().map(|&p| place.apply(p) - top));
        if let Some(fold) = cut.fold.filter(|_| place.on_fold) {
            work.piece(line.map(|&p| place.apply(mirror_across(fold, p)) - top));
        }
    }
    let within = (
        [FABRIC_SELVEDGE_MM, width_mm - FABRIC_SELVEDGE_MM],
        EDGE_PAD_MM,
    );
    let to_buy = |more: f64| {
        let laid = laid_mm + more;
        fabric_steps(laid + (FABRIC_MARGIN_SHARE * laid).max(FABRIC_MARGIN_MIN_MM))
    };
    let mut best: Option<(u32, f64)> = None;
    for parts in 1..=32 {
        if parts > MAX_PARTS && best.is_some() {
            break;
        }
        let Some(bottom) = work.lay(strips, parts, within, &mut out.strips) else {
            continue;
        };
        let more = (bottom + 2.0 * EDGE_PAD_MM - laid_mm).max(0.0);
        if best.is_none_or(|(_, least)| to_buy(more) < to_buy(least)) {
            best = Some((parts, more));
        }
        if to_buy(more) <= to_buy(0.0) {
            break;
        }
    }
    let (parts, more) = best.ok_or(FabricError::BadWidth)?;
    work.lay(strips, parts, within, &mut out.strips);
    Ok(more)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_from_negative_corners_sit_in_their_cells() {
        // A cut line around a piece: its box starts left of and above the origin.
        let boxes = [
            [DVec2::new(-10.0, -20.0), DVec2::new(90.0, 180.0)],
            [DVec2::new(-30.0, -5.0), DVec2::new(20.0, 45.0)],
            // Not flattened: no room.
            [DVec2::splat(f64::INFINITY), DVec2::splat(f64::INFINITY)],
            [DVec2::new(5.0, 5.0), DVec2::new(15.0, 25.0)],
        ];
        let mut out = Vec::new();
        let size = table_boxes(&boxes, 15.0, &mut out);
        // Cells at x = 0, 115, 115 + 50 + 15 (the empty column takes no gap), one row.
        assert_eq!(out[0], DVec2::new(10.0, 20.0));
        assert_eq!(out[1], DVec2::new(115.0 + 30.0, 5.0));
        assert_eq!(out[3], DVec2::new(180.0 - 5.0, -5.0));
        assert_eq!(size, DVec2::new(190.0, 200.0));
        for (at, b) in out.iter().zip(&boxes) {
            if b[0].is_finite() {
                assert!((*at + b[0]).min_element() >= 0.0);
                assert!((*at + b[1]).cmple(size).all());
            }
        }
    }
}
