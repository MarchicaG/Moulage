//! PDF writer for the pattern pieces (M2-T29, D38).
//!
//! [`write_pdf`] writes the file that is printed, glued, cut out of the toile and sewn:
//!
//! - **The cover**, one or more pages first, always A4 (D196): on A0 it can be printed at home,
//!   and the copy shop prints the pattern alone. The title, the size,
//!   a square of 100 mm to measure that nothing was scaled, the pieces, the fabric to buy
//!   (`mou_pattern::sheet::fabric_need`, rounded up to the 10 cm) and the order of sewing
//!   (`mou_pattern::seams::sewing_order`, M5-T08), the seams (letter, what they join, the
//!   length of each side) and, for A4, the map of the sheets with two lines on how to glue
//!   them.
//! - **One page per [`PageRect`]**, the size of the paper, in scale 1:1 (1 mm is
//!   72/25.4 pt, exactly): the cutting line continuous 0.35 mm, the seam line dashed
//!   0.2 mm, notches, grain line with its arrow, name, size and "cut 2, one mirrored" on
//!   every piece, the letter of every seam on both of its edges, inside the piece, along
//!   the edge. On A4 also the frame of the printable area, crop marks at the corners (and
//!   at the corners of the neighbours that fall on the overlap), the label of the sheet
//!   ("B3", "foglio 5 di 14") and which sheet is on each side. What a page draws is
//!   clipped to its printable area: what falls in the border is on the sheet next to it.
//!
//! Text is in the language of [`PrintMeta::lang`], in `Helvetica` and `Helvetica-Bold` with `WinAnsiEncoding`: no font is
//! embedded, the accents are one byte. The streams are not compressed (`pdf-writer` has no
//! compression without a new dependency): positions are written with three decimals, and
//! only what is on a page is in its stream.
//!
//! **Same inputs, same bytes**: no date, no identifier, no random number; the title is the
//! only metadata, and it comes from the caller.
//!
//! # Frame of the pieces
//!
//! The pieces are those of `sheet` (`pieces[i]` is at `sheet.at[i]`). The pieces given to
//! [`mou_pattern::seams::seams`] are the same, in the same order: a side of a seam or a
//! notch names a piece by its index here.
// `lang` is beside a `long`, a length already written, in many sentences.
#![allow(clippy::similar_names)]

mod band;
mod canvas;
mod centre;
mod collar;
mod collar_piece;
mod collar_text;
mod cuff;
mod edging;
mod elastic;
mod entry;
mod facing;
mod flounce;
mod fly;
mod interfacing;
mod lap;
mod measures;
mod place;
mod pocket;
mod slit;
mod text;
mod zip;

use crate::lang::{self, Lang};
use std::borrow::Cow;
use std::fmt;
use std::ops::Range;

use glam::DVec2;
use mou_pattern::allowance::{DartCap, NotchMark, NotchMarkKind, Pressed};
use mou_pattern::hem::faces_down;
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::seams::{
    SEAM_TOL_MM, SeamFit, SeamKind, SeamSide, SeamStep, SeamTable, StepKind, letters, sew_last,
    sewing_order,
};
use mou_pattern::sheet::{
    CentreSide, FABRIC_WIDTH_MM, FabricError, FabricLayout, FabricNeed, Layer, PageRect, Paper,
    PrintPiece, Sheet, TEST_SQUARE_MM, Turn,
};
use mou_pattern::strips::Strip;
use pdf_writer::{Finish, Name, Pdf, Rect, Ref, TextStr};

pub use band::{
    Band, BandMeets, BandNotch, BandPart, BandRefusal, BandStrip, Bands, CuffNote, CuffOpening,
    CuffRefusal, same_letters, strips,
};
use canvas::{Align, Canvas, Frame, Ink, PT_PER_MM};
pub use centre::{CentreMark, CentreOn};
pub use collar::{COLLAR_PIECES, CollarNotch, CollarNote, CollarRefusal, Collars};
pub use edging::{Edging, EdgingKind, strips_to_cut};
pub use elastic::{ElasticNote, ElasticPlace, ElasticRefusal};
pub use entry::{ENTRY_PLACES, EntryNote, EntryPlace, EntryRemedy, EntryVerdict, EntryWay};
pub use facing::{Facing, FacingEndNote, FacingPartNote, FacingRefusal, Facings};
pub use flounce::{FlounceHost, FlounceNote, FlounceRefusal, Flounces};
pub use fly::{Flies, FlyNote, FlyRefusal};
pub use lap::{LapNote, LapRefusal, Laps, band_crosses, strip_crosses};
pub use measures::BodyMeasures;
pub use pocket::{PocketNote, PocketRefusal, Pockets};
use text::Font;
use zip::Chosen;
pub use zip::{Zip, ZipEdge, ZipPlace, ZipStop, ZipTouch, Zips};

/// What the cover says about the print.
#[derive(Debug, Clone, Copy)]
pub struct PrintMeta<'a> {
    /// The language of every word of the print but the names and the title.
    pub lang: Lang,
    /// The garment, as the title of the cover.
    pub title: &'a str,
    /// The size, as it is read: "Taglia 44", "Su misura".
    pub size_label: &'a str,
    /// The body of the size, or of each size of a nested print; empty if it is not known.
    pub body: &'a [BodyMeasures],
    /// Some piece has a hem: the order of sewing ends with it (the seam table does not know
    /// the free edges).
    pub hem: bool,
    /// Where the middle of the body is on the pieces of a garment drawn without the mirror, whose
    /// edges are no centres: its name is written there. Those of the first size of a nested print.
    pub centres: &'a [CentreMark],
    /// Where the closed garment is left open to be put on (D116), from the core: one per
    /// run of seams of the centre that stays open, from the top down; empty for none.
    pub openings: &'a [Opening],
    /// How the garment is put on (M8-T06), a line under the title; `None` if it is not known.
    /// A note, not a refusal.
    pub entry: Option<&'a EntryNote>,
    /// The borders to finish with a strip or a waistband, the top first (M8-T06).
    pub edging: &'a [Edging],
    /// The zips the user chose (M8-T11): with one, `openings` are not said.
    pub zips: &'a Zips,
    /// The slits at the hem (M8), said with what a zip is.
    pub slits: &'a Zips,
    /// The waistbands (M8-T16): their parts are the last of the pieces.
    pub bands: &'a Bands,
    /// The facings (M8): their parts are the pieces before those of the bands.
    pub facings: &'a Facings,
    /// The pockets (M8): their bags are the pieces between the facings and the bands.
    pub pockets: &'a Pockets,
    /// The laps of the buttoned centres (M8): their facings are pieces after those of [`facings`](
    /// Self::facings), before the bags.
    pub laps: &'a Laps,
    /// The flies (M8): their facings and shields are the pieces between the bags and the bands.
    pub flies: &'a Flies,
    /// The shirt collars (M10): their pieces are between those of the flies and the bands.
    pub collars: &'a Collars,
    /// The flounce (M8): its rings are the pieces right after those of the garment.
    pub flounces: &'a Flounces,
}

/// A run of seams of a centre left open to put the garment on (D116, G2 of the review of
/// M5), all of it or above the mark of the opening: the core finds it; the cover says it in
/// the order of sewing, and the mark ([`OpeningMark`]) shows where the sewing stops.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Opening {
    /// The first seam of the run: the step of the sewing that joins the halves there.
    pub run: u32,
    /// How much of this run stays open, from its top down to the mark (all of it if
    /// `whole`), mm.
    pub open_mm: f64,
    /// How much of the centre stays open, all its runs together, mm: the same on each.
    pub total_mm: f64,
    /// The whole run stays open (it is above the hips); otherwise it is sewn from below up to
    /// the mark.
    pub whole: bool,
    /// The centre back (otherwise the front).
    pub back: bool,
    /// Where the sewing of the run stops; `None` if `whole`.
    pub mark: Option<OpeningMark>,
}

/// Where the sewing of a centre stops below its opening (N1 of the review M5-2): a small
/// circle on the seam line with "apertura" beside it, not a notch, so that it is not taken
/// for one of the notches of the seam.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpeningMark {
    /// The print piece it is on: index into the pieces given to the writer.
    pub piece: u32,
    /// On the seam line, in the frame of the piece.
    pub at: DVec2,
    /// The unit direction of the seam line there, in the order of the outline (the piece on
    /// its right, y down).
    pub along: DVec2,
}

/// What a nested print ([`write_nested_pdf`]) needs of each size, in the order of its layers.
#[derive(Debug, Clone, Copy)]
pub struct NestedSizes<'a> {
    pub sizes: &'a [u32],
    /// Whether each has a hem to sew, as [`PrintMeta::hem`]: one with a waistband there has not.
    pub hems: &'a [bool],
    /// The opening of each (D116), as [`PrintMeta::openings`].
    pub openings: &'a [&'a [Opening]],
    /// The zips of each, as [`PrintMeta::zips`].
    pub zips: &'a [&'a Zips],
    /// The slits of each, as [`PrintMeta::slits`].
    pub slits: &'a [&'a Zips],
    /// How each is put on, as [`PrintMeta::entry`].
    pub entries: &'a [Option<&'a EntryNote>],
    /// The borders of each to finish, as [`PrintMeta::edging`].
    pub edging: &'a [&'a [Edging]],
    /// The waistbands of each, as [`PrintMeta::bands`]: the last pieces of the layers are not
    /// their parts but the [`strips`] of all, with an empty piece where a size has none.
    pub bands: &'a [&'a Bands],
    /// The facings of each, as [`PrintMeta::facings`]: with the same parts at every size.
    pub facings: &'a [&'a Facings],
    /// The pockets of each, as [`PrintMeta::pockets`]: with the same bags at every size.
    pub pockets: &'a [&'a Pockets],
    /// The laps of each, as [`PrintMeta::laps`]: with the same facings at every size.
    pub laps: &'a [&'a Laps],
    /// The flies of each, as [`PrintMeta::flies`]: with the same pieces at every size.
    pub flies: &'a [&'a Flies],
    /// The shirt collars of each, as [`PrintMeta::collars`]: their pieces are in every layer,
    /// without an outline where a size has none.
    pub collars: &'a [&'a Collars],
    /// The flounce of each, as [`PrintMeta::flounces`]: its rings are pieces of every layer, without an
    /// outline where a size has not one.
    pub flounces: &'a [&'a Flounces],
}

/// Why a PDF was not written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfError {
    /// `sheet.at` does not have a place for each piece: the layout is not of these pieces.
    LayoutMismatch { pieces: usize, places: usize },
    /// [`write_nested_pdf`]: no layer, not a size for each layer, or a layer with another
    /// number of pieces than the first.
    LayersMismatch,
}

impl fmt::Display for PdfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LayoutMismatch { pieces, places } => {
                write!(f, "{pieces} pieces but the layout places {places}")
            }
            Self::LayersMismatch => write!(f, "the sizes do not have the same pieces"),
        }
    }
}

impl std::error::Error for PdfError {}

// --- Sizes, mm and pt ---------------------------------------------------------------------

/// Cutting line.
const CUT_MM: f64 = 0.35;
/// Seam line.
const SEAM_LINE_MM: f64 = 0.2;
/// Dashes of the seam line: drawn, gap.
const SEAM_DASH_MM: [f64; 2] = [2.0, 1.2];
/// The blank round the name of a piece, mm.
const NAME_PAD_MM: f64 = 1.2;
/// The words on a sheet all inside a piece: size, pt, and grey.
const MIDDLE_PT: f64 = 10.0;
const MIDDLE_GRAY: f64 = 0.6;
/// How much smaller the name of a piece is written, in turn, to be whole on one sheet, and the least
/// size of its lines then, pt.
const NAME_SCALES: [f64; 4] = [1.0, 0.85, 0.7, 0.6];
const NAME_LEAST_PT: f64 = 5.0;
/// Notches.
const NOTCH_MM: f64 = 0.5;
/// The circle of the mark of the opening (D116, N1 of the review M5-2): radius and line, mm;
/// the word beside it, pt, and how far into the piece from the seam line, mm.
const OPENING_RADIUS_MM: f64 = 3.0;
const OPENING_LINE_MM: f64 = 0.3;
const OPENING_WORD_PT: f64 = 7.0;
const OPENING_WORD_MM: f64 = 7.0;
/// Grain line.
const GRAIN_MM: f64 = 0.25;
/// Arrow of the grain line: length and half width.
const ARROW_MM: [f64; 2] = [5.0, 1.3];
/// A grain line shorter than this has no arrows.
const ARROW_MIN_MM: f64 = 16.0;
/// A grain line shorter than this has no writing.
const GRAIN_TEXT_MIN_MM: f64 = 32.0;
/// A letter of a seam is this far from the seam line, inside the piece.
const LETTER_INSET_MM: f64 = 7.0;
/// Arms of a crop mark, from its centre.
const CROP_ARM_MM: f64 = 4.0;
/// Wave of an edge that is gathered: its length along the edge, about, mm (M3-T26).
const WAVE_LENGTH_MM: f64 = 10.0;
/// Half the height of the wave, mm.
const WAVE_AMPLITUDE_MM: f64 = 0.8;
/// How far inside the piece the words of a gathered edge are, mm: beyond the letter.
const GATHER_INSET_MM: f64 = LETTER_INSET_MM + 6.0;
/// Margin of the cover and the width it writes in, mm.
const COVER_MARGIN_MM: f64 = 15.0;
/// What the cover is printed on, whatever the sheets are (D196).
const COVER_PAPER: Paper = Paper::A4Tiled;
const COVER_WIDTH_MM: f64 = 180.0;
/// How far down the cover the line that says how the garment is put on is, mm.
const ENTRY_MM: f64 = 40.0;
/// The cutting line of each size of a nested print after the first, which is continuous
/// (M5-T09): dashes in mm, drawn and gap in turn; with round caps a dash of 0.01 mm is a dot
/// as wide as the line. Told apart in black and white, and from the seam line (thinner,
/// dashes of 2 mm) and the fold (dash and dot of 14 mm, thicker). Nine sizes at most.
pub const SIZE_DASHES_MM: [&[f64]; 8] = [
    &[6.0, 2.0],
    &[0.01, 1.4],
    &[9.0, 1.6, 2.0, 1.6],
    &[3.0, 1.5],
    &[0.01, 1.3, 0.01, 1.3, 6.0, 1.3],
    &[13.0, 2.2],
    &[5.0, 1.4, 0.01, 1.4],
    &[2.0, 1.0, 2.0, 1.0, 8.0, 1.0],
];
/// Between the middles of the numbers of two sizes, mm.
const SIZE_LABEL_APART_MM: f64 = 5.5;
/// The number of a size along its cutting line: size, pt, and about how far apart, mm.
const SIZE_LABEL_PT: f64 = 9.0;
const SIZE_LABEL_EVERY_MM: f64 = 320.0;
/// The most numbers of a size along one cutting line.
const SIZE_LABELS_MAX: usize = 6;

/// Writes the PDF of the print into `out` (emptied first).
///
/// `pieces[i]` is at `sheet.at[i]` and is piece `i` of `seams`; the PDF has one page more
/// than `sheet.pages`: the cover. With no pieces it has only the cover. What does
/// not fit on the cover goes on on as many pages as it takes, before the sheets.
/// Returns how many pages there are.
///
/// # Errors
///
/// [`PdfError::LayoutMismatch`] if `sheet.at` is not as long as `pieces`. Points that are
/// not numbers are left out; nothing here panics on the data of the user.
pub fn write_pdf(
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    out: &mut Vec<u8>,
) -> Result<usize, PdfError> {
    write(pieces, seams, sheet, meta, None, Some(out)).map(PageCount::total)
}

/// How many pages a PDF has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageCount {
    /// The cover and what goes on from it, before the sheets: A4 pages, whatever the paper.
    pub instructions: usize,
    /// The sheets with the pieces.
    pub sheets: usize,
}

impl PageCount {
    pub const fn total(self) -> usize {
        self.instructions + self.sheets
    }
}

/// The pages [`write_pdf`] would write: the instructions are laid out, the sheets are not drawn.
///
/// # Errors
///
/// As [`write_pdf`].
pub fn count_pages(
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
) -> Result<PageCount, PdfError> {
    write(pieces, seams, sheet, meta, None, None)
}

/// Writes the PDF of several sizes of the same garment nested in each other (M5-T09, D111)
/// into `out` (emptied first): what [`write_pdf`] writes of `layers[0]`, with on it the
/// cutting line, the darts and the notches of every other layer, each size in a line of its
/// own (continuous for the first, then [`SIZE_DASHES_MM`]: it is printed in black and
/// white), its number written along its cutting line, and a legend on the cover. The seam
/// line, the letters, the grain, the name and the marks of the centre are those of
/// `layers[0]` only, as are the seams of the cover (`seams`); the fabric is said for every
/// size. `sizes` has the size of each layer, its opening (D116) and its zips; `sheet` is the
/// layout of the layers ([`mou_pattern::sheet::layout_layers`]). With one layer it is
/// [`write_pdf`] of it with `meta`, byte for byte.
///
/// # Errors
///
/// [`PdfError::LayoutMismatch`] as [`write_pdf`]; [`PdfError::LayersMismatch`] if there is
/// not a size for each layer, or a layer has not as many pieces as the first.
pub fn write_nested_pdf(
    layers: &[Layer<'_>],
    sizes: &NestedSizes<'_>,
    seams: &SeamTable,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    out: &mut Vec<u8>,
) -> Result<usize, PdfError> {
    nested(layers, sizes, seams, sheet, meta, Some(out)).map(PageCount::total)
}

/// The pages [`write_nested_pdf`] would write, as [`count_pages`].
///
/// # Errors
///
/// As [`write_nested_pdf`].
pub fn count_nested_pages(
    layers: &[Layer<'_>],
    sizes: &NestedSizes<'_>,
    seams: &SeamTable,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
) -> Result<PageCount, PdfError> {
    nested(layers, sizes, seams, sheet, meta, None)
}

fn nested(
    layers: &[Layer<'_>],
    sizes: &NestedSizes<'_>,
    seams: &SeamTable,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    out: Option<&mut Vec<u8>>,
) -> Result<PageCount, PdfError> {
    let Some(first) = layers.first() else {
        return Err(PdfError::LayersMismatch);
    };
    if !one_for_each(layers, sizes) {
        return Err(PdfError::LayersMismatch);
    }
    if layers.len() == 1 {
        return write(first.pieces, seams, sheet, meta, None, out);
    }
    if sheet.at.len() != first.pieces.len() {
        return Err(PdfError::LayoutMismatch {
            pieces: first.pieces.len(),
            places: sheet.at.len(),
        });
    }
    // With a zip at any size the openings found by themselves are not said (M8-T11).
    let none = vec![&[][..]; layers.len()];
    let mut sizes = *sizes;
    if sizes.zips.iter().any(|z| !z.zips.is_empty()) {
        sizes.openings = &none;
    }
    // The facings have the letters after those of the bands of every size.
    let every = band::every(sizes.bands);
    let last = every.bands.iter().map(|b| b.label).max();
    let facings: Vec<Facings> = (sizes.facings.iter())
        .map(|of| of.with_letters_after(last))
        .collect();
    let facings: Vec<&Facings> = facings.iter().collect();
    sizes.facings = &facings;
    // The facings of the buttons those after them, and the pockets those after these.
    let labels = facings.iter().flat_map(|of| &of.facings);
    let labels = labels.filter(|f| f.refused.is_none()).map(|f| f.label);
    let last = labels.chain(last).max();
    let laps: Vec<Laps> = (sizes.laps.iter())
        .map(|of| of.with_letters_after(last))
        .collect();
    let laps: Vec<&Laps> = laps.iter().collect();
    sizes.laps = &laps;
    let labels = laps.iter().flat_map(|of| of.held()).map(|l| l.label);
    let last = labels.chain(last).max();
    let pockets: Vec<Pockets> = (sizes.pockets.iter())
        .map(|of| of.with_letters_after(last))
        .collect();
    let pockets: Vec<&Pockets> = pockets.iter().collect();
    sizes.pockets = &pockets;
    let labels = pockets.iter().flat_map(|of| &of.pockets);
    let labels = labels.filter(|p| p.refused.is_none()).map(|p| p.label);
    let last = labels.chain(last).max();
    let flies: Vec<Flies> = (sizes.flies.iter())
        .map(|of| of.with_letters_after(last))
        .collect();
    let flies: Vec<&Flies> = flies.iter().collect();
    sizes.flies = &flies;
    // Then those of the shirt collars, and last those of the flounces.
    let labels = flies.iter().flat_map(|of| &of.flies);
    let labels = labels.filter(|f| f.refused.is_none()).map(|f| f.label);
    let collars = collar::lettered(sizes.collars, labels.chain(last).max());
    let last = collar::last_letter(&collars, last);
    let every_collar = collar::every(&collars);
    let collars: Vec<&Collars> = collars.iter().collect();
    sizes.collars = &collars;
    let flounces = flounce::lettered(sizes.flounces, &flies, last);
    let flounces: Vec<&Flounces> = flounces.iter().collect();
    sizes.flounces = &flounces;
    let mut nest = Nest::new(layers, sizes, sheet);
    band::end_labels(&mut nest, sheet);
    let of_collars = PrintMeta {
        bands: &every,
        collars: &every_collar,
        ..*meta
    };
    collar_piece::end_labels(&mut nest, &of_collars);
    // A strip is drawn as the size where it is longest: not always the first, which may not have it.
    let mut pieces = first.pieces.to_vec();
    let from = pieces.len().saturating_sub(nest.strips.len());
    for (i, strip) in (from..).zip(&nest.strips) {
        let of = layers.get(strip.base).and_then(|l| l.pieces.get(i));
        if let (Some(to), Some(of)) = (pieces.get_mut(i), of) {
            *to = *of;
        }
    }
    // So is a ring of a flounce, which not every size has, as the first that has it.
    for (i, piece) in pieces.iter_mut().enumerate().take(from) {
        if let Some(of) = layers
            .get(first_with(layers, i))
            .and_then(|l| l.pieces.get(i))
        {
            *piece = *of;
        }
    }
    let meta = PrintMeta {
        bands: &every,
        facings: facings[0],
        pockets: pockets[0],
        laps: laps[0],
        flies: flies[0],
        collars: &every_collar,
        flounces: flounces[0],
        ..*meta
    };
    write(&pieces, seams, sheet, &meta, Some(&nest), out)
}

/// Whether `sizes` has one of everything for each layer, and the layers have the same pieces.
fn one_for_each(layers: &[Layer<'_>], sizes: &NestedSizes<'_>) -> bool {
    let counts = [
        sizes.sizes.len(),
        sizes.hems.len(),
        sizes.openings.len(),
        sizes.zips.len(),
        sizes.slits.len(),
        sizes.entries.len(),
        sizes.edging.len(),
        sizes.bands.len(),
        sizes.facings.len(),
        sizes.pockets.len(),
        sizes.laps.len(),
        sizes.flies.len(),
        sizes.collars.len(),
        sizes.flounces.len(),
    ];
    let pieces = |l: &Layer<'_>| l.pieces.len();
    counts.iter().all(|n| *n == layers.len())
        && layers.windows(2).all(|l| pieces(&l[0]) == pieces(&l[1]))
}

/// The first layer that has piece `i`: the others have one without an outline there.
fn first_with(layers: &[Layer<'_>], i: usize) -> usize {
    let has = |l: &Layer<'_>| l.pieces.get(i).is_some_and(|p| !p.cut_line.is_empty());
    layers.iter().position(has).unwrap_or(0)
}

fn names_of(pieces: &[PrintPiece<'_>], nest: Option<&Nest<'_>>, lang: Lang) -> Vec<String> {
    // A name in a script the PDF cannot write is "Piece N" (N from 1, as the UI says it)
    // (M3-T06).
    let mut names: Vec<String> = pieces
        .iter()
        .enumerate()
        .map(|(i, p)| piece_name_text(p.name, i, lang))
        .collect();
    if let Some(nest) = nest {
        band::name_sizes(&mut names, nest, lang);
    }
    names
}

/// Puts on the pieces what the parts of the garment have of their own.
fn dress(
    infos: &mut [PieceInfo],
    pieces: &[PrintPiece<'_>],
    names: &[String],
    seams: &SeamTable,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) {
    band::dress(infos, pieces, names, sheet, meta, nest);
    facing::dress(infos, pieces, names, seams, sheet, meta, nest);
    pocket::dress(infos, pieces, sheet, meta, nest);
    lap::dress(infos, pieces, seams, sheet, meta, nest);
    collar_piece::dress(infos, pieces, names, sheet, meta, nest);
}

/// Writes the PDF into `out`, or only counts its pages without one.
fn write(
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    out: Option<&mut Vec<u8>>,
) -> Result<PageCount, PdfError> {
    if sheet.at.len() != pieces.len() {
        return Err(PdfError::LayoutMismatch {
            pieces: pieces.len(),
            places: sheet.at.len(),
        });
    }
    let mut names = names_of(pieces, nest, meta.lang);
    flounce::name_rings(&mut names, meta, nest);
    collar::name_sizes(&mut names, meta, nest);
    let title = title_text(meta.title, meta.lang);
    let openings = pocket::openings_at_sizes(meta, pieces, nest);
    let chosen = Chosen::new(meta.zips, nest).beside(&openings);
    let meta = &PrintMeta {
        title: &title,
        openings: if chosen.is_empty() {
            meta.openings
        } else {
            &[]
        },
        ..*meta
    };
    let mut infos = piece_infos(pieces, &names, seams, sheet, meta, nest);
    if let Some(nest) = nest {
        nest.stretch_folds(sheet, &mut infos);
        nest.clear_opening_word(sheet, &mut infos);
        gathers_on_cover(&mut infos, pieces, meta.lang);
    }
    dress(&mut infos, pieces, &names, seams, sheet, meta, nest);
    write_words(&mut infos, pieces, seams, sheet, meta, &chosen, nest);
    let square_at = square_on(sheet, pieces, &infos, nest);
    let tested = square_at.map(|(n, _)| n);
    let covers = cover(pieces, &names, seams, sheet, meta, &chosen, nest, tested);
    let count = PageCount {
        instructions: covers.len(),
        sheets: sheet.pages.len(),
    };
    let Some(out) = out else {
        return Ok(count);
    };
    let draw = |n: usize| {
        let square_at = square_at.filter(|(on, _)| *on == n).map(|(_, at)| at);
        sheet_page((pieces, &infos), sheet, n, square_at, nest, meta.lang)
    };
    file(&covers, (count.sheets, sheet.paper), draw, meta, out);
    Ok(count)
}

/// Writes the file of `covers`, then of as many `sheets` as `draw` draws, one at a time.
fn file(
    covers: &[Canvas],
    (sheets, paper): (usize, Paper),
    draw: impl Fn(usize) -> Canvas,
    meta: &PrintMeta<'_>,
    out: &mut Vec<u8>,
) {
    let page_count = covers.len() + sheets;
    let catalog = Ref::new(1);
    let tree = Ref::new(2);
    let regular = Ref::new(3);
    let bold = Ref::new(4);
    let info = Ref::new(5);
    let page_ref = |i: usize| Ref::new(6 + 2 * i32::try_from(i).unwrap_or(0));
    let content_ref = |i: usize| Ref::new(7 + 2 * i32::try_from(i).unwrap_or(0));

    let mut pdf = Pdf::new();
    {
        let mut cat = pdf.catalog(catalog);
        cat.pages(tree);
        // Print at the size of the page, not fitted to it.
        cat.viewer_preferences()
            .pair(Name(b"PrintScaling"), Name(b"None"));
        // The Italian prints keep the bytes they are pinned with (`pdf_bytes`): no tag there.
        match meta.lang {
            Lang::En => {
                cat.lang(TextStr(meta.lang.code()));
            }
            Lang::It => {}
        }
    }
    pdf.pages(tree)
        .kids((0..page_count).map(page_ref))
        .count(i32::try_from(page_count).unwrap_or(i32::MAX));
    pdf.type1_font(regular)
        .base_font(Name(b"Helvetica"))
        .encoding_predefined(Name(b"WinAnsiEncoding"));
    pdf.type1_font(bold)
        .base_font(Name(b"Helvetica-Bold"))
        .encoding_predefined(Name(b"WinAnsiEncoding"));
    pdf.document_info(info).title(TextStr(meta.title));

    // Page sizes are a few thousand points: `f32` holds them to a thousandth.
    #[allow(clippy::cast_possible_truncation)]
    let media = |paper: Paper| {
        let mm = paper.page_mm();
        let (x, y) = (mm.x * PT_PER_MM, mm.y * PT_PER_MM);
        Rect::new(0.0, 0.0, x as f32, y as f32)
    };
    for i in 0..page_count {
        let sheet_canvas;
        let (canvas, paper) = if let Some(cover) = covers.get(i) {
            (cover, COVER_PAPER)
        } else {
            sheet_canvas = draw(i - covers.len());
            (&sheet_canvas, paper)
        };
        let mut page = pdf.page(page_ref(i));
        page.media_box(media(paper))
            .parent(tree)
            .contents(content_ref(i));
        let mut resources = page.resources();
        resources
            .fonts()
            .pair(Name(Font::Regular.resource()), regular)
            .pair(Name(Font::Bold.resource()), bold);
        resources.finish();
        page.finish();
        pdf.stream(content_ref(i), &canvas.buf);
    }
    out.clear();
    out.extend_from_slice(&pdf.finish());
}

/// Where the test square goes on the sheets of A0, which are not printed with the cover: the sheet,
/// and its corner in the plane. `None` on A4, and if there is no room.
fn square_on(
    sheet: &Sheet,
    pieces: &[PrintPiece<'_>],
    infos: &[PieceInfo],
    nest: Option<&Nest<'_>>,
) -> Option<(usize, DVec2)> {
    if sheet.paper != Paper::A0 {
        return None;
    }
    let mut cuts = Vec::new();
    let mut add = |piece: &PrintPiece<'_>, at: DVec2, turn: Turn, area: Option<[DVec2; 2]>| {
        let line: Vec<DVec2> = turned(&piece.cut_line.points, turn)
            .iter()
            .map(|&p| p + at)
            .collect();
        cuts.extend(area.map(|area| (line, area)));
    };
    for (i, (piece, info)) in pieces.iter().zip(infos).enumerate() {
        add(piece, info.at, info.turn, info.area);
        let Some(nest) = nest else { continue };
        for (layer, places) in nest.layers.iter().zip(&nest.places).skip(1) {
            if let (Some(piece), Some(place)) = (layer.pieces.get(i), places.get(i)) {
                add(piece, place.at, info.turn, place.area);
            }
        }
    }
    place::square_spot(sheet, &cuts, TEST_SQUARE_MM)
}

/// The slits of the print, that know where the pockets are.
fn slits_of<'a>(
    pieces: &[PrintPiece<'_>],
    meta: &PrintMeta<'a>,
    nest: Option<&Nest<'a>>,
) -> Chosen<'a> {
    Chosen::slits(meta.slits, nest).beside(&pocket::openings_at_sizes(meta, pieces, nest))
}

/// Writes on the pieces the words of the flies, of the zips, of the slits and of the pockets.
fn write_words(
    infos: &mut [PieceInfo],
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    chosen: &Chosen<'_>,
    nest: Option<&Nest<'_>>,
) {
    fly::dress(infos, pieces, sheet, meta, nest);
    flounce::dress(infos, pieces, seams, sheet, meta, nest);
    let openings = pocket::openings_at_sizes(meta, pieces, nest);
    let slits = slits_of(pieces, meta, nest);
    for of in [chosen, &slits, &Chosen::pockets(&openings)] {
        for (i, piece) in pieces.iter().enumerate().filter(|_| !of.is_empty()) {
            let words = zip::words(of, i, piece, &infos[i], sheet, nest, meta.lang);
            infos[i].zip_words.extend(words);
        }
    }
    for of in [chosen, &slits] {
        for (i, piece) in pieces.iter().enumerate().filter(|_| !of.is_empty()) {
            let words = zip::shared_words(of, i, piece, &infos[i], sheet, nest, meta.lang);
            infos[i].zip_words.extend(words);
        }
    }
    cuff::dress(infos, pieces, sheet, meta, nest);
}

// --- What every page needs of a piece ---------------------------------------------------------

/// The name of a piece, its size and its copies: lines of text, centred on a point.
struct NameBlock {
    /// The turn of the piece: the lines go down along `turn.apply(Y)`.
    turn: Turn,
    centre: DVec2,
    /// Font, size in pt and text of each line.
    lines: Vec<(Font, f64, String)>,
    /// Half the size of the block in the plane, mm.
    half: DVec2,
    /// What it was shrunk by to the room round the label point; 1 if it is whole.
    scale: f64,
    /// It may go elsewhere on its piece. That of a facing or of a front may only leave the lines
    /// of the other sizes: the words of the piece are placed round it.
    free: bool,
}

/// The name of piece `index` as the PDF writes it: its own if something of it can be written,
/// otherwise "Piece N" with N the position of the piece from 1, as the UI shows it.
fn piece_name_text(name: &str, index: usize, lang: Lang) -> String {
    let name = lang::shown_name(name, lang).unwrap_or(name);
    let written = text::legible(name, lang);
    let said = written.trim();
    let nameless = text::nameless(lang);
    if said.is_empty() || (said == nameless && name.trim() != nameless) {
        format!("{nameless} {}", index + 1)
    } else {
        written.into_owned()
    }
}

/// The title of the garment as the PDF writes it: "Pattern" if nothing of it can be.
fn title_text(title: &str, lang: Lang) -> String {
    let said = text::legible(title, lang);
    let said = said.trim();
    let nameless = text::nameless(lang);
    if said.is_empty() || (said == nameless && title.trim() != nameless) {
        match lang {
            Lang::En => "Pattern",
            Lang::It => "Cartamodello",
        }
        .to_owned()
    } else {
        title.to_owned()
    }
}

/// `points` of a piece as they lie in the plane before [`PieceInfo::at`] is added.
fn turned(points: &[DVec2], turn: Turn) -> Cow<'_, [DVec2]> {
    if turn == Turn::None {
        Cow::Borrowed(points)
    } else {
        Cow::Owned(points.iter().map(|&p| turn.apply(p)).collect())
    }
}

/// A piece, ready to draw: its places in the plane of the layout.
struct PieceInfo {
    at: DVec2,
    /// How the piece lies on the sheet: everything of it, texts included, turns with it.
    turn: Turn,
    /// Box of the cutting line in the plane, `None` for a piece with none.
    area: Option<[DVec2; 2]>,
    /// The writing in the piece.
    name: Option<NameBlock>,
    /// The grain line, in the frame of the piece: moved off the darts and the letters.
    grain: [DVec2; 2],
    /// The letters of the seams: centre in the plane, angle, letter.
    letters: Vec<(DVec2, f64, String)>,
    /// The edges that are gathered (M3-T26): edge, and the words on it as centre, angle, text.
    gathers: Vec<(usize, (DVec2, f64, String))>,
    /// The centre of the garment: the fold, the writing along it (M3-T18).
    centre: centre::CentreMarks,
    /// The mark of the opening (D116) on the piece, in the plane: its centre and the unit
    /// direction of the seam line there.
    opening: Option<(DVec2, DVec2)>,
    /// How far into the piece from the mark "apertura" is written, mm: past the marks of the
    /// other sizes when nested.
    opening_word_mm: f64,
    /// Where the sewing starts at the ends of the zips (M8-T11) and of the slits, in the plane, and their words.
    zip_stops: Vec<DVec2>,
    /// The ends of the openings of the pockets (M8).
    pocket_stops: Vec<DVec2>,
    zip_words: Vec<zip::Words>,
    /// What only a waistband has (M8-T16).
    band: Option<band::Marks>,
    /// What only a part of a facing has (M8).
    facing: Option<facing::Marks>,
    /// What only a buttoned centre has (M8).
    lap: Option<lap::Marks>,
    /// The topstitching of a front with a fly (M8).
    fly: Option<fly::Marks>,
    /// What only a ring of a flounce has (M8).
    flounce: Option<flounce::Marks>,
    /// What only a piece of a collar has (M10).
    collar: Option<collar_piece::Marks>,
    /// The circles of a cuff that opens, on its sleeve (M10).
    cuff: Option<cuff::Stops>,
    /// The layer of a nested print it is drawn as: not the first where that has not the piece.
    layer: usize,
}

fn bbox_of(points: &[DVec2], at: DVec2, turn: Turn) -> Option<[DVec2; 2]> {
    let mut it = points
        .iter()
        .filter(|p| p.is_finite())
        .map(|&p| turn.apply(p) + at);
    let first = it.next()?;
    Some(it.fold([first; 2], |b, p| [b[0].min(p), b[1].max(p)]))
}

fn piece_infos(
    pieces: &[PrintPiece<'_>],
    names: &[String],
    seams: &SeamTable,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) -> Vec<PieceInfo> {
    let after_bags = pocket::after_bags(meta, nest);
    let after = facing::after_parts(meta, nest);
    let pockets = pocket::openings(meta.pockets, pieces);
    pieces
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let at = sheet.at[i];
            let part = facing::part_index(meta.facings, i, pieces.len(), after);
            let buttoned = lap::part_of(meta, nest, i, pieces.len());
            let flown = fly::part_of(meta, nest, i, pieces.len());
            let lined = matches!(flown, Some((_, fly::Part::Facing)));
            let turn = sheet.turn.get(i).copied().unwrap_or_default();
            let area = bbox_of(&p.cut_line.points, at, turn);
            let mut name = (area.is_some() && !p.piece.is_empty() && p.piece.label_at.is_finite())
                .then(|| {
                    name_block(
                        p,
                        &names[i],
                        part.is_some() || buttoned.is_some() || lined,
                        meta,
                        (at, turn),
                    )
                });
            let mut letters = seam_letters(i, p.piece, seams, (at, turn));
            letters.extend(band::letters_on(meta.bands, i, p.piece, (at, turn)));
            let faced = facing::letters_on(meta.facings, i, part, p.piece, (at, turn));
            letters.extend(faced);
            let of = lap::letters_on(meta, i, buttoned, pieces, seams, (at, turn));
            letters.extend(of);
            let lap = lap::marks_on(meta.laps, i, p, (at, turn));
            let bag = pocket::bag_index(meta.pockets, i, pieces.len(), after_bags);
            let of = pocket::letters_on(meta.pockets, i, bag, p.piece, (at, turn), &letters);
            letters.extend(of);
            let of = fly::letters_on(meta, i, flown, p.piece, (at, turn), &letters);
            letters.extend(of);
            let of = flounce::letters_on(meta, nest, i, p.piece, (at, turn), &letters);
            letters.extend(of);
            let of = collar::letters_on(meta, i, p.piece, (at, turn), &letters);
            letters.extend(of);
            let fly = fly::marks_on(meta.flies, i, (at, turn));
            let gathers = gather_words(i, p, seams, (at, turn), meta.lang);
            let opening = opening_mark(meta.openings, i, (at, turn));
            let stops = meta.zips.stops_on(i).chain(meta.slits.stops_on(i));
            let zip_stops: Vec<DVec2> = stops.map(|q| turn.apply(q) + at).collect();
            let pocket_stops = pockets.stops_on(i).map(|q| turn.apply(q) + at);
            let pocket_stops: Vec<DVec2> = pocket_stops.collect();
            let grain = clear_grain(p, (at, turn), name.as_ref(), &letters);
            if let Some(name) = &mut name {
                let mut avoid = name_avoids(p, (at, turn), grain, &letters, &gathers, opening);
                // Before the last, which is the grain line.
                let circles = zip_stops
                    .iter()
                    .chain(&pocket_stops)
                    .map(|&c| place::around(c, OPENING_RADIUS_MM));
                avoid.splice(0..0, circles);
                avoid.splice(0..0, lap.iter().flat_map(lap::Marks::areas));
                avoid.splice(0..0, fly.iter().flat_map(fly::Marks::areas));
                place_name(name, i, p, sheet, avoid, nest);
            }
            let centre = centre_marks(
                (i, p, meta),
                (at, turn),
                sheet,
                name.as_ref(),
                &letters,
                grain,
                lap.as_ref(),
            );
            PieceInfo {
                at,
                turn,
                area,
                name,
                grain,
                letters,
                gathers,
                centre,
                opening,
                opening_word_mm: OPENING_WORD_MM,
                zip_stops,
                pocket_stops,
                zip_words: Vec::new(),
                band: None,
                facing: None,
                lap,
                fly,
                flounce: None,
                collar: None,
                cuff: None,
                layer: nest.map_or(0, |nest| first_with(nest.layers, i)),
            }
        })
        .collect()
}

/// The grain line of `p` in its own frame, off its darts, `letters` and the symbol of the fold
/// (`place::grain_line`).
fn clear_grain(
    p: &PrintPiece<'_>,
    (at, turn): (DVec2, Turn),
    name: Option<&NameBlock>,
    letters: &[(DVec2, f64, String)],
) -> [DVec2; 2] {
    let grain = p.cut_line.grain;
    let Some(name) = name else {
        return grain;
    };
    let to_piece = |q: DVec2| match turn {
        Turn::None => q - at,
        Turn::Quarter => DVec2::new((q - at).y, -(q - at).x),
    };
    let letters: Vec<DVec2> = letters.iter().map(|(c, ..)| to_piece(*c)).collect();
    let (a, b) = (
        to_piece(name.centre - name.half),
        to_piece(name.centre + name.half),
    );
    let pad = DVec2::splat(2.0);
    let name = [a.min(b) - pad, a.max(b) + pad];
    place::grain_line(p.piece, grain, (&letters, p.cut_line.fold), name)
}

/// What the name of a piece keeps clear of when it moves, in the plane: the letters, the
/// notches, the words of the gathered edges, the mark of the opening, the arrows of the grain
/// line and the word on it; last, the whole grain line ([`place_name`] gives it up first).
fn name_avoids(
    p: &PrintPiece<'_>,
    (at, turn): (DVec2, Turn),
    grain: [DVec2; 2],
    letters: &[(DVec2, f64, String)],
    gathers: &[(usize, (DVec2, f64, String))],
    opening: Option<(DVec2, DVec2)>,
) -> Vec<[DVec2; 2]> {
    let to_plane = |v: DVec2| turn.apply(v) + at;
    let mut out: Vec<[DVec2; 2]> = letters
        .iter()
        .map(|(c, ..)| place::around(*c, 4.0))
        .collect();
    for mark in p.notches {
        let (a, b) = (to_plane(mark.from), to_plane(mark.to));
        out.push([a.min(b), a.max(b)]);
    }
    for (_, (c, _, words)) in gathers {
        let half = text::width(Font::Regular, 8.0, words) / PT_PER_MM / 2.0;
        out.push(place::around(*c, half));
    }
    if let Some((c, along)) = opening {
        let inwards = DVec2::new(along.y, -along.x);
        out.push(place::around(c, OPENING_RADIUS_MM));
        out.push(place::around(c + inwards * OPENING_WORD_MM, 6.0));
    }
    let [a, b] = grain.map(to_plane);
    out.extend([a, b].map(|end| place::around(end, ARROW_MM[0])));
    out.push(place::around((a + b) / 2.0, 7.0));
    out.push([a.min(b) - DVec2::splat(1.0), a.max(b) + DVec2::splat(1.0)]);
    out
}

/// Moves the name of piece `i` to where it is whole on one sheet, clear of the lines of the
/// piece, those of the other sizes too, and of `avoid` (`place::name_spot`); one that is so already
/// stays where it is. One that was shrunk to the room round the label point, which a lengthened hem
/// leaves near the waist, is written whole where the piece has the room. If there is no
/// such place off the grain line, the last of `avoid`, the line runs under the name; and if there is
/// none there either the name is written smaller ([`NAME_SCALES`]).
fn place_name(
    name: &mut NameBlock,
    i: usize,
    p: &PrintPiece<'_>,
    sheet: &Sheet,
    mut avoid: Vec<[DVec2; 2]>,
    nest: Option<&Nest<'_>>,
) {
    let turn = name.turn;
    let place = |points: &[DVec2], at: DVec2| -> Vec<DVec2> {
        points.iter().map(|&q| turn.apply(q) + at).collect()
    };
    let outline = place(&p.piece.points, sheet.at[i]);
    let mut lines = Vec::new();
    let grain = avoid.pop();
    if let Some(nest) = nest {
        for (layer, places) in nest.layers.iter().zip(&nest.places) {
            let (Some(piece), Some(to)) = (layer.pieces.get(i), places.get(i)) else {
                continue;
            };
            lines.push(place(&piece.cut_line.points, to.at));
            lines.push(place(&piece.piece.points, to.at));
            avoid.extend(to.labels.iter().map(|(c, _)| place::around(*c, 4.0)));
        }
    }
    let mut off_grain = avoid.clone();
    off_grain.extend(grain);
    let shrunk = name.free && name.scale < 1.0;
    let own = [name.centre - name.half, name.centre + name.half];
    let on_line = |line: &Vec<DVec2>| line.windows(2).any(|w| place::crosses(w[0], w[1], own));
    let on_mark = name.free && avoid.iter().any(|b| boxes_meet(*b, own));
    let touches = on_mark || lines.iter().any(on_line);
    let smallest = name.lines.iter().map(|l| l.1).fold(f64::INFINITY, f64::min);
    let spot = |scale: f64, moves: bool| {
        let at = (name.centre, name.half * scale);
        let spot =
            |avoid: &[[DVec2; 2]]| place::name_spot((sheet, moves), at, &outline, &lines, avoid);
        Some((spot(&off_grain).or_else(|| spot(&avoid))?, scale))
    };
    let whole = shrunk.then(|| spot(1.0 / name.scale, true)).flatten();
    let found = whole.or_else(|| {
        let scales = NAME_SCALES.into_iter();
        scales
            .filter(|&s| s >= 1.0 || s * smallest >= NAME_LEAST_PT)
            .find_map(|scale| spot(scale, touches))
    });
    if let Some((centre, scale)) = found {
        name.centre = centre;
        name.half *= scale;
        for line in &mut name.lines {
            line.1 *= scale;
        }
    }
}

/// The mark of the opening on print piece `i` among `openings`, in the plane: its centre and
/// the unit direction of the seam line there.
fn opening_mark(
    openings: &[Opening],
    i: usize,
    (at, turn): (DVec2, Turn),
) -> Option<(DVec2, DVec2)> {
    let mark = openings
        .iter()
        .filter_map(|o| o.mark)
        .find(|m| m.piece as usize == i)?;
    let centre = turn.apply(mark.at) + at;
    centre.is_finite().then(|| (centre, turn.apply(mark.along)))
}

/// The mark of the opening: a circle on the seam line, and with `word` "apertura" beside it,
/// inside the piece, along the seam (N1 of the review M5-2).
fn draw_opening(
    c: &mut Canvas,
    (centre, along): (DVec2, DVec2),
    word: Option<f64>,
    here: [DVec2; 2],
    lang: Lang,
) {
    let pad = DVec2::splat(word.unwrap_or(0.0) + OPENING_WORD_MM + 12.0);
    if !boxes_meet([centre - pad, centre + pad], here) {
        return;
    }
    c.dash_mm(None);
    c.width_mm(OPENING_LINE_MM);
    c.circle(centre, OPENING_RADIUS_MM);
    if let Some(word_mm) = word {
        // The piece is on the right of the outline (y down): inwards is (along.y, -along.x).
        let inwards = DVec2::new(along.y, -along.x);
        let angle = reading_angle(along, Turn::None);
        c.fill_gray(0.0);
        c.text(
            Font::Regular,
            OPENING_WORD_PT,
            centre + inwards * word_mm,
            Align::Centre,
            angle,
            match lang {
                Lang::En => "opening",
                Lang::It => "apertura",
            },
        );
    }
}

/// The kind of centre of `piece`, if it has an edge of that kind.
fn has_centre(piece: &PrintPiece<'_>, kind: CentreKind) -> bool {
    piece.centre.iter().flatten().any(|c| c.kind == kind)
}

/// How a piece is cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Copies {
    One,
    OnFold,
    /// Two, one mirrored.
    Pair,
}

/// A piece with a sewn centre is two, one mirrored, whatever else it says.
fn copies_of(piece: &PrintPiece<'_>) -> Copies {
    if has_centre(piece, CentreKind::Fold) {
        Copies::OnFold
    } else if piece.mirrored_pair || has_centre(piece, CentreKind::Seam) {
        Copies::Pair
    } else {
        Copies::One
    }
}

/// [`copies_of`] as it is written on the piece and on the cover.
fn copies_text(piece: &PrintPiece<'_>, lang: Lang) -> &'static str {
    match (lang, copies_of(piece)) {
        (Lang::En, Copies::One) => "Cut 1",
        (Lang::En, Copies::OnFold) => "Cut 1 on the fold",
        (Lang::En, Copies::Pair) => "Cut 1 pair (2 mirrored)",
        (Lang::It, Copies::One) => "Tagliare 1",
        (Lang::It, Copies::OnFold) => "Tagliare 1 sulla piega",
        (Lang::It, Copies::Pair) => "Tagliare 2: uno in specchio",
    }
}

/// The marks of the centre of a piece, placed clear of its name, letters, notches and grain.
#[allow(clippy::too_many_arguments)]
fn centre_marks(
    (i, p, meta): (usize, &PrintPiece<'_>, &PrintMeta<'_>),
    (at, turn): (DVec2, Turn),
    sheet: &Sheet,
    name: Option<&NameBlock>,
    letters: &[(DVec2, f64, String)],
    grain: [DVec2; 2],
    lap: Option<&lap::Marks>,
) -> centre::CentreMarks {
    let own = |m: &&CentreMark| m.piece as usize == i;
    if !p.centre.iter().any(Option::is_some) && !meta.centres.iter().any(|m| own(&m)) {
        return centre::CentreMarks::default();
    }
    let to_plane = |v: DVec2| turn.apply(v) + at;
    let around = |c: DVec2, half: DVec2| [c - half, c + half];
    let mut avoid = Vec::new();
    if let Some(n) = name {
        avoid.push(around(n.centre, n.half + DVec2::splat(1.2)));
    }
    avoid.extend(letters.iter().map(|(c, ..)| around(*c, DVec2::splat(5.0))));
    for mark in p.notches {
        let (a, b) = (to_plane(mark.from), to_plane(mark.to));
        avoid.push([a.min(b) - DVec2::splat(1.0), a.max(b) + DVec2::splat(1.0)]);
    }
    let (g0, g1) = (to_plane(grain[0]), to_plane(grain[1]));
    avoid.push([
        g0.min(g1) - DVec2::splat(4.5),
        g0.max(g1) + DVec2::splat(4.5),
    ]);
    avoid.extend(lap.into_iter().flat_map(lap::Marks::areas));
    let cut: Vec<DVec2> = p.cut_line.points.iter().map(|&q| to_plane(q)).collect();
    let buttoned = |e| meta.laps.buttoned(i, e);
    let mut out = centre::marks(p, &cut, sheet, avoid.clone(), to_plane, buttoned, meta.lang);
    if out.writings.is_empty() {
        let on = meta.centres.iter().filter(own);
        out.writings = centre::middles(p, &cut, sheet, avoid, (at, turn), on, meta.lang);
    }
    out
}

/// The name of the piece, its size and how many to cut, centred on the label point (until
/// [`place_name`]) and
/// shrunk to fit the room there is (a circle of `label_room_mm`).
fn name_block(
    p: &PrintPiece<'_>,
    name: &str,
    facing: bool,
    meta: &PrintMeta<'_>,
    (at, turn): (DVec2, Turn),
) -> NameBlock {
    let mut lines = vec![
        (Font::Bold, 14.0, name.to_owned()),
        (Font::Regular, 9.0, meta.size_label.to_owned()),
        (Font::Regular, 9.0, copies_text(p, meta.lang).to_owned()),
    ];
    if facing {
        // A narrow piece with a long name: what it is, and under it of which piece.
        if let Some((what, of)) = name.split_once(facing::OF) {
            what.clone_into(&mut lines[0].2);
            lines.insert(1, (Font::Bold, 14.0, of.to_owned()));
        }
        lines.push((
            Font::Regular,
            9.0,
            facing::interfacing_text(p, meta.lang).to_owned(),
        ));
    }
    let width_pt = lines
        .iter()
        .map(|(f, s, t)| text::width(*f, *s, t))
        .fold(0.0, f64::max);
    let height_pt: f64 = lines.iter().map(|(_, s, _)| s * 1.3).sum();
    let diag_mm = width_pt.hypot(height_pt) / PT_PER_MM;
    let mut room = 2.0 * p.piece.label_room_mm * 0.95;
    if facing {
        // So narrow that the blank round the name would reach the cutting line.
        room -= 2.0 * NAME_PAD_MM * std::f64::consts::SQRT_2;
    }
    let scale = if room > 0.0 && diag_mm > room {
        (room / diag_mm).max(0.45)
    } else {
        1.0
    };
    for line in &mut lines {
        line.1 *= scale;
    }
    let mut half = DVec2::new(width_pt * scale, height_pt * scale) / (2.0 * PT_PER_MM);
    if turn != Turn::None {
        half = DVec2::new(half.y, half.x);
    }
    NameBlock {
        turn,
        centre: turn.apply(p.piece.label_at) + at,
        lines,
        half,
        scale,
        free: !facing,
    }
}

/// The middle of edge `edge` of `piece` and the unit vector along it there.
fn edge_middle(piece: &PatternPiece, edge: usize) -> Option<(DVec2, DVec2)> {
    let pts = piece.edge_points(edge);
    let total: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    if pts.len() < 2 || !total.is_finite() || total <= 0.0 {
        return None;
    }
    let mut left = total / 2.0;
    for w in pts.windows(2) {
        let len = w[0].distance(w[1]);
        if len >= left && len > 0.0 {
            let dir = (w[1] - w[0]) / len;
            return Some((w[0] + dir * left, dir));
        }
        left -= len;
    }
    None
}

/// The letter of every seam edge of piece `index`, inside the piece, along the edge.
fn seam_letters(
    index: usize,
    piece: &PatternPiece,
    seams: &SeamTable,
    (at, turn): (DVec2, Turn),
) -> Vec<(DVec2, f64, String)> {
    (0..piece.edges.len())
        .filter_map(|e| edge_letter(piece, e, seams.label_of(index, e)?, (at, turn)))
        .collect()
}

/// The letter `label` beside the middle of edge `edge` of `piece`: centre, angle, text.
fn edge_letter(
    piece: &PatternPiece,
    edge: usize,
    label: u32,
    (at, turn): (DVec2, Turn),
) -> Option<(DVec2, f64, String)> {
    // Counter-clockwise on the table: the inside is on the left of the outline; with y down
    // that is the right of the direction of travel when the shoelace sum is negative.
    let inward = if piece.signed_area() < 0.0 { 1.0 } else { -1.0 };
    let (mid, dir) = edge_middle(piece, edge)?;
    let normal = DVec2::new(dir.y, -dir.x) * inward;
    let centre = turn.apply(mid + normal * LETTER_INSET_MM) + at;
    let dir = turn.apply(dir);
    let mut angle = (-dir.y).atan2(dir.x);
    if angle.cos() < -1e-9 {
        angle += std::f64::consts::PI;
    }
    // Along a vertical edge a turned piece reads from the bottom up.
    if turn != Turn::None && angle.cos().abs() <= 1e-9 && angle.sin() < 0.0 {
        angle += std::f64::consts::PI;
    }
    Some((centre, angle, letters(label).as_str().to_owned()))
}

/// The words on every gathered edge of piece `index`: edge, centre, angle, text. The sides of
/// seams from the seam table, then the free edges the piece says are gathered (M3-T26b).
fn gather_words(
    index: usize,
    print: &PrintPiece<'_>,
    seams: &SeamTable,
    (at, turn): (DVec2, Turn),
    lang: Lang,
) -> Vec<(usize, (DVec2, f64, String))> {
    let piece = print.piece;
    let inward = if piece.signed_area() < 0.0 { 1.0 } else { -1.0 };
    let mut out = Vec::new();
    let seam_sides = seams.seams.iter().filter_map(|seam| {
        let g = seam.gather()?;
        let side = seam.sides[g.side];
        (side.piece as usize == index).then(|| {
            (
                side.edge as usize,
                gather_text(g.is_ease(), g.from_mm, g.to_mm, lang),
            )
        })
    });
    let free =
        print.gather.iter().enumerate().filter_map(|(edge, g)| {
            g.map(|g| (edge, gather_text(g.ease, g.from_mm, g.to_mm, lang)))
        });
    for (edge, words) in seam_sides.chain(free) {
        let Some((mid, dir)) = edge_middle(piece, edge) else {
            continue;
        };
        let normal = DVec2::new(dir.y, -dir.x) * inward;
        let centre = turn.apply(mid + normal * GATHER_INSET_MM) + at;
        let dir = turn.apply(dir);
        let mut angle = (-dir.y).atan2(dir.x);
        if angle.cos() < -1e-9 {
            angle += std::f64::consts::PI;
        }
        if turn != Turn::None && angle.cos().abs() <= 1e-9 && angle.sin() < 0.0 {
            angle += std::f64::consts::PI;
        }
        out.push((edge, (centre, angle, words)));
    }
    out
}

/// What is written on a gathered side of a seam and on the cover.
fn seam_gather_text(g: &mou_pattern::seams::Gather, lang: Lang) -> String {
    gather_text(g.is_ease(), g.from_mm, g.to_mm, lang)
}

/// What is written on a gathered edge and on the cover.
fn gather_text(ease: bool, from_mm: f64, to_mm: f64, lang: Lang) -> String {
    let (from, to) = (lang::mm(from_mm, lang), lang::mm(to_mm, lang));
    match (lang, ease) {
        (Lang::En, true) => format!("ease in from {from} to {to} mm"),
        (Lang::En, false) => format!("gather from {from} to {to} mm"),
        (Lang::It, true) => format!("molleggiare da {from} a {to} mm"),
        (Lang::It, false) => format!("arricciare da {from} a {to} mm"),
    }
}

/// A free edge of a nested print is gathered to a length of its size: the cover says each (M1).
fn gathers_on_cover(infos: &mut [PieceInfo], pieces: &[PrintPiece<'_>], lang: Lang) {
    for (info, piece) in infos.iter_mut().zip(pieces) {
        for (edge, (.., words)) in &mut info.gathers {
            if let Some(g) = piece.gather.get(*edge).copied().flatten() {
                gather_on_cover(g.ease, lang).clone_into(words);
            }
        }
    }
}

/// What is written on a gathered free edge of a nested print, where every size has its length.
const fn gather_on_cover(ease: bool, lang: Lang) -> &'static str {
    match (lang, ease) {
        (Lang::En, true) => "ease in: see the cover",
        (Lang::En, false) => "gather: see the cover",
        (Lang::It, true) => "molleggiare: vedi copertina",
        (Lang::It, false) => "arricciare: vedi copertina",
    }
}

/// `points` as a wave: the same ends, the same course, a sine of `WAVE_AMPLITUDE_MM` to
/// either side whose length is `WAVE_LENGTH_MM` or a little under, a whole number of them.
fn wavy(points: &[DVec2]) -> Vec<DVec2> {
    let total: f64 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
    if points.len() < 2 || !total.is_finite() || total <= 0.0 {
        return points.to_vec();
    }
    let waves = (total / WAVE_LENGTH_MM).round().clamp(1.0, 10_000.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let steps = waves as u32 * 8;
    let mut out = Vec::with_capacity(steps as usize + 1);
    let (mut seg, mut before) = (0, 0.0);
    for k in 0..=steps {
        let t = f64::from(k) / f64::from(steps);
        let s = total * t;
        while seg + 2 < points.len() && before + points[seg].distance(points[seg + 1]) < s {
            before += points[seg].distance(points[seg + 1]);
            seg += 1;
        }
        let (a, b) = (points[seg], points[seg + 1]);
        let len = a.distance(b);
        let dir = if len > 0.0 { (b - a) / len } else { DVec2::X };
        let on = a + dir * (s - before);
        let phase = std::f64::consts::TAU * waves * t;
        let off = if k == 0 || k == steps {
            0.0
        } else {
            WAVE_AMPLITUDE_MM * phase.sin()
        };
        out.push(on + DVec2::new(dir.y, -dir.x) * off);
    }
    out
}

// --- Sizes nested (M5-T09) -----------------------------------------------------------------------

/// The sizes of a nested print, ready to draw.
struct Nest<'a> {
    layers: &'a [Layer<'a>],
    sizes: &'a [u32],
    /// Whether each layer has a hem to sew.
    hems: &'a [bool],
    /// The openings of each layer (D116).
    openings: &'a [&'a [Opening]],
    /// The zips of each layer (M8-T11).
    zips: &'a [&'a Zips],
    /// The slits of each layer (M8).
    slits: &'a [&'a Zips],
    /// How each layer is put on, and its borders to finish (M8-T06).
    entries: &'a [Option<&'a EntryNote>],
    edging: &'a [&'a [Edging]],
    /// The waistbands of each layer (M8-T16).
    bands: &'a [&'a Bands],
    facings: &'a [&'a Facings],
    /// The pockets of each layer, and their openings (M8).
    pockets: &'a [&'a Pockets],
    pocket_openings: Vec<Zips>,
    laps: &'a [&'a Laps],
    flies: &'a [&'a Flies],
    collars: &'a [&'a Collars],
    flounces: &'a [&'a Flounces],
    /// The pieces the waistbands are cut in: the last of each layer.
    strips: Vec<BandStrip>,
    /// `places[k][i]`: piece `i` of layer `k`.
    places: Vec<Vec<LayerPlace>>,
}

/// A piece of a layer in the plane of the layout.
struct LayerPlace {
    /// Where the origin of its frame is: `sheet.at[i]` plus its shift, turned.
    at: DVec2,
    /// The box of its cutting line in the plane.
    area: Option<[DVec2; 2]>,
    /// The numbers of the size along its cutting line: centre and angle.
    labels: Vec<(DVec2, f64)>,
}

impl<'a> Nest<'a> {
    fn new(
        layers: &'a [Layer<'a>],
        NestedSizes {
            sizes,
            hems,
            openings,
            zips,
            slits,
            entries,
            edging,
            bands,
            facings,
            pockets,
            laps,
            flies,
            collars,
            flounces,
        }: NestedSizes<'a>,
        sheet: &Sheet,
    ) -> Self {
        let m = layers.len();
        let of_size = layers.iter().zip(pockets);
        let pocket_openings = of_size
            .map(|(layer, of)| pocket::openings(of, layer.pieces))
            .collect();
        // The numbers of the sizes on every piece so far, in the plane.
        let pieces = layers.iter().map(|l| l.pieces.len()).max().unwrap_or(0);
        let mut taken: Vec<Vec<DVec2>> = vec![Vec::new(); pieces];
        let places = layers
            .iter()
            .enumerate()
            .map(|(k, layer)| {
                layer
                    .pieces
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let turn = sheet.turn.get(i).copied().unwrap_or_default();
                        let at = sheet.at.get(i).copied().unwrap_or_default()
                            + turn.apply(layer.shift(i));
                        LayerPlace {
                            at,
                            area: bbox_of(&p.cut_line.points, at, turn),
                            labels: size_labels(p.cut_line, k, m, |q| {
                                let q = turn.apply(q) + at;
                                let own = place::around(q, 0.5 * SIZE_LABEL_APART_MM);
                                // Nor on what the sheet prints of its own.
                                let marks = place::sheet_marks(sheet, own);
                                let free = !marks.iter().any(|&m| boxes_meet(m, own))
                                    && taken[i]
                                        .iter()
                                        .all(|p| p.distance(q) >= SIZE_LABEL_APART_MM);
                                if free {
                                    taken[i].push(q);
                                }
                                free
                            })
                            .into_iter()
                            .map(|(q, dir)| {
                                (turn.apply(q) + at, reading_angle(turn.apply(dir), turn))
                            })
                            .collect(),
                        }
                    })
                    .collect()
            })
            .collect();
        Self {
            layers,
            sizes,
            hems,
            openings,
            zips,
            slits,
            entries,
            edging,
            bands,
            facings,
            pockets,
            pocket_openings,
            laps,
            flies,
            collars,
            flounces,
            strips: strips(bands),
            places,
        }
    }

    /// Writes "apertura" of every piece past the marks of the other sizes, inwards: the marks
    /// of the sizes lie a few millimetres apart, each on the seam line of its size.
    fn clear_opening_word(&self, sheet: &Sheet, infos: &mut [PieceInfo]) {
        for (i, info) in infos.iter_mut().enumerate() {
            let Some((centre, along)) = info.opening else {
                continue;
            };
            let inwards = DVec2::new(along.y, -along.x);
            let turn = sheet.turn.get(i).copied().unwrap_or_default();
            let farthest = self
                .places
                .iter()
                .zip(self.openings)
                .skip(1)
                .filter_map(|(places, of)| {
                    let at = places.get(i)?.at;
                    opening_mark(of, i, (at, turn)).map(|(c, _)| (c - centre).dot(inwards))
                })
                .fold(0.0, f64::max);
            info.opening_word_mm = OPENING_WORD_MM + farthest;
        }
    }

    /// Lengthens the line of the fold of every piece of the first layer, along itself, so that
    /// it covers the fold of the piece in every layer: the folds lie on one line (the shifts
    /// put them there), but a smaller size may reach a little past an end of the largest.
    fn stretch_folds(&self, sheet: &Sheet, infos: &mut [PieceInfo]) {
        for (i, info) in infos.iter_mut().enumerate() {
            let Some([a, b]) = info.centre.fold else {
                continue;
            };
            let len = a.distance(b);
            if len <= 0.0 {
                continue;
            }
            let along = (b - a) / len;
            let turn = sheet.turn.get(i).copied().unwrap_or_default();
            let (mut low, mut high) = (0.0_f64, len);
            for (layer, places) in self.layers.iter().zip(&self.places).skip(1) {
                let (Some(piece), Some(place)) = (layer.pieces.get(i), places.get(i)) else {
                    continue;
                };
                let Some(fold) = piece
                    .cut_line
                    .fold
                    .filter(|_| has_centre(piece, CentreKind::Fold))
                else {
                    continue;
                };
                for end in fold {
                    let t = (turn.apply(end) + place.at - a).dot(along);
                    if t.is_finite() {
                        (low, high) = (low.min(t), high.max(t));
                    }
                }
            }
            info.centre.fold = Some([a + along * low, a + along * high]);
        }
    }

    /// The box of piece `i` with all its layers, from that of the first, `first`.
    fn area(&self, i: usize, first: Option<[DVec2; 2]>) -> Option<[DVec2; 2]> {
        self.places
            .iter()
            .skip(1)
            .filter_map(|layer| layer.get(i)?.area)
            .fold(first, |u, b| match u {
                Some(u) => Some([u[0].min(b[0]), u[1].max(b[1])]),
                None => Some(b),
            })
    }
}

/// The angle text along `dir` (in the plane, y down) is written at so that it reads from the
/// left, or from the bottom up along an upright edge of a turned piece.
fn reading_angle(dir: DVec2, turn: Turn) -> f64 {
    let mut angle = (-dir.y).atan2(dir.x);
    if angle.cos() < -1e-9 {
        angle += std::f64::consts::PI;
    }
    if turn != Turn::None && angle.cos().abs() <= 1e-9 && angle.sin() < 0.0 {
        angle += std::f64::consts::PI;
    }
    angle
}

/// Where the number of layer `k` of `m` goes along `cut` (in the frame of the piece): about
/// every [`SIZE_LABEL_EVERY_MM`], two at least, the layers in between each other so that two
/// numbers do not meet; never on the fold (nothing is cut there) nor on a segment too short
/// to hold it, nor where it is not `free`, if there is another place. Point and unit vector along
/// the line.
fn size_labels(
    cut: &mou_pattern::allowance::CutLine,
    layer: usize,
    layers: usize,
    mut free: impl FnMut(DVec2) -> bool,
) -> Vec<(DVec2, DVec2)> {
    let pts = &cut.points;
    let total: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    if pts.len() < 2 || !total.is_finite() || total <= 0.0 {
        return Vec::new();
    }
    let on_fold = |from: DVec2, to: DVec2| {
        cut.fold.is_some_and(|[f0, f1]| {
            let span = f1 - f0;
            let len = span.length();
            len > 0.0
                && [from, to]
                    .iter()
                    .all(|&p| (span.perp_dot(p - f0) / len).abs() <= 0.05)
        })
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = ((total / SIZE_LABEL_EVERY_MM).round() as usize).clamp(2, SIZE_LABELS_MAX);
    // Where the numbers of this layer fall between those of the first: a fraction of a step.
    // A few layers and a few numbers: exact in f64.
    #[allow(clippy::cast_precision_loss)]
    let (offset, count_f) = ((layer as f64 + 0.5) / layers.max(1) as f64, count as f64);
    let mut out = Vec::with_capacity(count);
    for j in 0..count {
        #[allow(clippy::cast_precision_loss)]
        let mut at_mm = (j as f64 + offset) / count_f * total;
        let mut place = None;
        // Along the line, a step at a time, to a segment that can hold the number.
        for _ in 0..40 {
            let mut before = 0.0;
            let mut found = None;
            for w in pts.windows(2) {
                let len = w[0].distance(w[1]);
                if before + len >= at_mm {
                    found = Some((w[0], w[1], len, at_mm - before));
                    break;
                }
                before += len;
            }
            let Some((from, to, len, along)) = found else {
                break;
            };
            if len >= 4.0 && !on_fold(from, to) {
                let dir = (to - from) / len;
                let at = from + dir * along.clamp(0.0, len);
                if free(at) {
                    place = Some((at, dir));
                    break;
                }
                place = place.or(Some((at, dir)));
            }
            at_mm = (at_mm + 5.0) % total;
        }
        out.extend(place);
    }
    out
}

/// The line of layer `k` (0 is continuous).
fn size_dash(c: &mut Canvas, k: usize) {
    match k.checked_sub(1).and_then(|j| SIZE_DASHES_MM.get(j)) {
        Some(d) => c.dashes_mm(d),
        None => c.dash_mm(None),
    }
}

/// Piece `i` of every layer but the first, on the page `here`: its cutting line in the line of
/// its size, the lips and the caps of its darts in that line, thinner, its notches.
fn draw_layers(
    c: &mut Canvas,
    nest: &Nest<'_>,
    i: usize,
    info: &PieceInfo,
    here: [DVec2; 2],
    keep: &impl Fn(DVec2, DVec2) -> bool,
    lang: Lang,
) {
    let turn = info.turn;
    c.stroke_gray(0.0);
    c.round_caps();
    for (k, (layer, places)) in nest.layers.iter().zip(&nest.places).enumerate() {
        // The first is drawn whole, but a strip of a band as another size.
        if k == 0 && !band::is_strip(nest, i) {
            continue;
        }
        let (Some(piece), Some(place)) = (layer.pieces.get(i), places.get(i)) else {
            continue;
        };
        if !place.area.is_some_and(|a| boxes_meet(a, here)) {
            continue;
        }
        if band::draw_layer(c, nest, (k, i), info.turn, here)
            || collar_piece::draw_layer(c, nest, (k, i), info, here)
        {
            continue;
        }
        let at = place.at;
        // On the fold nothing is cut, as on the largest: the folds lie on one line (G1).
        let fold = centre::CentreMarks {
            fold: piece
                .cut_line
                .fold
                .filter(|_| has_centre(piece, CentreKind::Fold))
                .map(|f| f.map(|p| turn.apply(p) + at)),
            ..centre::CentreMarks::default()
        };
        let off_fold = |a: DVec2, b: DVec2| keep(a, b) && !fold.on_fold(a, b);
        size_dash(c, k);
        c.width_mm(CUT_MM);
        c.polyline(&turned(&piece.cut_line.points, turn), at, off_fold);
        // The darts: where they are sewn changes with the size.
        c.width_mm(SEAM_LINE_MM);
        for cap in &piece.cut_line.darts {
            for e in cap.edges[0]..=cap.edges[1] {
                let lip = piece.piece.edge_points(e as usize);
                c.polyline(&turned(lip, turn), at, keep);
            }
            let leg = |m: DVec2, l: DVec2| [turn.apply(m), turn.apply(l)];
            c.polyline(&leg(cap.mouth[0], cap.legs[0]), at, keep);
            c.polyline(&leg(cap.mouth[1], cap.legs[1]), at, keep);
        }
        c.dash_mm(None);
        c.width_mm(NOTCH_MM);
        c.butt_caps();
        for mark in piece.notches {
            draw_notch(c, mark, (at, turn), here);
        }
        c.round_caps();
        // The mark of the opening of the size, without the word: that of the largest says it.
        let openings = nest.openings.get(k).copied().unwrap_or(&[]);
        if let Some(mark) = opening_mark(openings, i, (at, turn)) {
            draw_opening(c, mark, None, here, lang);
        }
        for zips in [nest.zips.get(k), nest.slits.get(k)].into_iter().flatten() {
            zip::draw_stops(c, zips.stops_on(i).map(|q| turn.apply(q) + at), here);
        }
        if let Some(of) = nest.pocket_openings.get(k) {
            pocket::draw_stops(c, of.stops_on(i).map(|q| turn.apply(q) + at), here);
        }
    }
}

/// The numbers of the sizes of piece `i` along their cutting lines, each on a white ground
/// that breaks the line under it.
fn draw_size_labels(c: &mut Canvas, nest: &Nest<'_>, i: usize, here: [DVec2; 2]) {
    let cap = text::CAP_HEIGHT * SIZE_LABEL_PT / PT_PER_MM;
    for (places, &size) in nest.places.iter().zip(nest.sizes) {
        let Some(place) = places.get(i) else {
            continue;
        };
        let said = size.to_string();
        let half_w = text::width(Font::Bold, SIZE_LABEL_PT, &said) / PT_PER_MM / 2.0 + 0.8;
        let half_h = cap / 2.0 + 0.7;
        for &(centre, angle) in &place.labels {
            let pad = DVec2::splat(half_w.max(half_h));
            if !boxes_meet([centre - pad, centre + pad], here) {
                continue;
            }
            // Along the text, in the plane (y down), and across it.
            let along = DVec2::new(angle.cos(), -angle.sin());
            let across = DVec2::new(-along.y, along.x);
            let (u, v) = (along * half_w, across * half_h);
            c.fill_gray(1.0);
            c.quad([
                centre - u - v,
                centre + u - v,
                centre + u + v,
                centre - u + v,
            ]);
            c.fill_gray(0.0);
            c.text(
                Font::Bold,
                SIZE_LABEL_PT,
                centre,
                Align::Centre,
                angle,
                &said,
            );
        }
    }
}

/// The legend of the sizes on the cover: a stretch of the line of each, and its number.
fn size_legend(
    c: &mut Canvas,
    nest: &Nest<'_>,
    bodies: &[BodyMeasures],
    flow: &mut Flow,
    x: f64,
    lang: Lang,
) {
    let Some(&first) = nest.sizes.first() else {
        return;
    };
    let (title, mut said, fold) = match lang {
        Lang::En => (
            "Sizes",
            format!(
                "Cut along the line of your size. Each size has its own kind of line, with its \
                 number written along it, and its own darts and notches. The seam line, the \
                 letters, the grainline and the name are drawn only once, on size IT {first}. For \
                 the other sizes, sew at the same distance from the edge."
            ),
            " The fold line is the same for all the sizes: do not cut along it.",
        ),
        Lang::It => (
            "Taglie",
            format!(
                "Ritaglia sulla linea della tua taglia: ognuna ha il suo tratto e il suo numero \
                 scritto lungo la linea, con le sue pince e le sue tacche. Linea di cucitura, \
                 lettere, drittofilo e nome sono disegnati una volta, sulla taglia {first}: per le \
                 altre cuci alla stessa distanza dal bordo."
            ),
            " La linea della piega è una sola per tutte le taglie: lì non si taglia.",
        ),
    };
    flow.title(c, x, title);
    if nest.layers[0]
        .pieces
        .iter()
        .any(|p| has_centre(p, CentreKind::Fold))
    {
        said.push_str(fold);
    }
    let body = |size: u32| {
        let of = bodies.iter().find(|b| b.size == Some(size))?;
        of.text(lang)
    };
    let measured = nest.sizes.iter().all(|&size| body(size).is_some());
    if measured {
        said.push(' ');
        said.push_str(measures::choose(lang));
    }
    for part in text::wrap(Font::Regular, 9.0, COVER_WIDTH_MM * PT_PER_MM, &said) {
        flow.line(c, Font::Regular, 9.0, x, &part);
    }
    // With its body a size takes twice the room.
    let per_row: usize = if measured { 2 } else { 4 };
    #[allow(clippy::cast_precision_loss)]
    let cell = COVER_WIDTH_MM / per_row as f64;
    for (row, sizes) in nest.sizes.chunks(per_row).enumerate() {
        let step = 9.0 * 1.6 / PT_PER_MM;
        if !flow.room(c, step) {
            return;
        }
        flow.y += step;
        for (j, &size) in sizes.iter().enumerate() {
            let k = row * per_row + j;
            #[allow(clippy::cast_precision_loss)]
            let at = DVec2::new(x + cell * j as f64, flow.y - 1.2);
            c.save();
            c.stroke_gray(0.0);
            c.round_caps();
            c.width_mm(CUT_MM);
            size_dash(c, k);
            c.line(at, at + DVec2::new(16.0, 0.0));
            c.restore();
            c.fill_gray(0.0);
            let label = match lang {
                Lang::En => format!("Size IT {size}"),
                Lang::It => format!("Taglia {size}"),
            };
            let from = at + DVec2::new(19.0, 1.2);
            c.text(Font::Bold, 9.0, from, Align::Left, 0.0, &label);
            if let Some(of) = body(size).filter(|_| measured) {
                let past = text::width(Font::Bold, 9.0, &label) / PT_PER_MM + 2.0;
                let from = from + DVec2::new(past, 0.0);
                c.text(Font::Regular, 8.0, from, Align::Left, 0.0, &of);
            }
        }
    }
}

// --- A sheet -------------------------------------------------------------------------------------

/// Whether the box of segment `a` `b` meets the box `min` `max`.
fn meets(a: DVec2, b: DVec2, min: DVec2, max: DVec2) -> bool {
    a.min(b).cmple(max).all() && a.max(b).cmpge(min).all()
}

fn boxes_meet(a: [DVec2; 2], b: [DVec2; 2]) -> bool {
    a[0].cmple(b[1]).all() && a[1].cmpge(b[0]).all()
}

/// The label of a sheet in the grid: the row as letters, the column as a number, from 1.
fn sheet_label(page: &PageRect) -> String {
    format!("{}{}", letters(page.row).as_str(), page.col + 1)
}

/// Where the words at the top of a sheet start, from its corner, mm: there, if nothing else is. Beside
/// the cross of the sheet before it, 10 mm in, not on it.
const SHEET_LABEL_AT_MM: DVec2 = DVec2::new(12.0, 6.0);
/// Else the first place with nothing in it, by steps of this, mm, from the top.
const SHEET_LABEL_STEP_MM: DVec2 = DVec2::new(8.0, 4.0);
/// Kept clear round them, mm, if there is a place with so much.
const SHEET_LABEL_CLEAR_MM: f64 = 2.0;

/// The words at the top of sheet `n`: "A1 · sheet 1 of 3".
fn sheet_label_text(sheet: &Sheet, n: usize, lang: Lang) -> String {
    let label = sheet_label(&sheet.pages[n]);
    let (n, count) = (n + 1, sheet.pages.len());
    match lang {
        Lang::En => format!("{label} \u{B7} sheet {n} of {count}"),
        Lang::It => format!("{label} \u{B7} foglio {n} di {count}"),
    }
}

/// The box of [`sheet_label_text`] in the plane, with a little room round it, where it starts at the
/// corner of the sheet.
fn sheet_label_box(sheet: &Sheet, n: usize, lang: Lang) -> [DVec2; 2] {
    let at = sheet.pages[n].min;
    let wide = text::width(Font::Bold, 9.0, &sheet_label_text(sheet, n, lang)) / PT_PER_MM;
    let high = text::CAP_HEIGHT * 9.0 / PT_PER_MM;
    [
        at + DVec2::new(-0.8, -high - 0.7),
        at + DVec2::new(wide + 0.8, 0.7),
    ]
}

/// The canvas of sheet `n`, empty.
fn sheet_canvas(sheet: &Sheet, n: usize) -> Canvas {
    Canvas::new(Frame {
        shift: DVec2::splat(sheet.paper.border_mm()) - sheet.pages[n].min,
        height_mm: sheet.paper.page_mm().y,
    })
}

/// What is on sheet `n` of the pieces, clipped to the printable area.
fn draw_pieces(
    c: &mut Canvas,
    (pieces, infos): (&[PrintPiece<'_>], &[PieceInfo]),
    sheet: &Sheet,
    n: usize,
    nest: Option<&Nest<'_>>,
    lang: Lang,
) {
    let (min, max) = (sheet.pages[n].min, sheet.pages[n].max);
    let (lo, hi) = (min - DVec2::splat(2.0), max + DVec2::splat(2.0));
    let keep = |a: DVec2, b: DVec2| meets(a, b, lo, hi);
    let here = [lo, hi];
    c.save();
    c.clip_rect(min, max);
    c.stroke_gray(0.0);
    c.fill_gray(0.0);
    // Without the corners: a bit of a line there is on the sheets beside too, and this one looks
    // blank with it.
    let corner = DVec2::splat(sheet.paper.overlap_mm());
    c.watch([DVec2::X, DVec2::Y].map(|axis| [min + corner * axis, max - corner * axis]));
    for (i, (piece, info)) in pieces.iter().zip(infos).enumerate() {
        let area = nest.map_or(info.area, |nest| nest.area(i, info.area));
        if !area.is_some_and(|a| boxes_meet(a, here)) {
            continue;
        }
        // The words of a piece of the garment go over the lines of the other sizes.
        if nest.is_some() && info.band.is_none() && info.collar.is_none() {
            c.hold_words();
        }
        draw_piece(c, piece, info, here, &keep, lang);
        if let Some(nest) = nest {
            draw_layers(c, nest, i, info, here, &keep, lang);
            c.write_words();
            draw_size_labels(c, nest, i, here);
            zip::draw_stop_sizes(c, nest, i, info.turn, here);
        }
    }
    if !c.seen() {
        draw_middle(c, pieces, infos, (min + max) / 2.0, nest, lang);
    }
    c.restore();
}

/// The content of the page of `sheet.pages[n]`; `square_at`: the corner of the test square, if it is
/// on this sheet.
fn sheet_page(
    of: (&[PrintPiece<'_>], &[PieceInfo]),
    sheet: &Sheet,
    n: usize,
    square_at: Option<DVec2>,
    nest: Option<&Nest<'_>>,
    lang: Lang,
) -> Canvas {
    let page = &sheet.pages[n];
    let (min, max) = (page.min, page.max);
    let label = sheet_label_box(sheet, n, lang);
    let moved = |by: DVec2| label.map(|p| p + by);
    let mut c = sheet_canvas(sheet, n);
    c.note_ink();
    draw_pieces(&mut c, of, sheet, n, nest, lang);
    let marks = |c: &mut Canvas| {
        if sheet.paper.overlap_mm() > 0.0 {
            crop_marks(c, sheet, page);
            neighbours(c, sheet, page);
        }
    };
    // The words go where there is nothing of the pieces nor the square; at another place than the
    // usual one, which is beside the crosses, not on the marks of the sheet either.
    let mut others = sheet_canvas(sheet, n);
    others.note_ink();
    if let Some(at) = square_at {
        square(&mut others, at, SQUARE_SAID);
    }
    let mut ink = c.take_ink();
    ink.extend(others.take_ink());
    let free = |ink: &[Ink], at: DVec2, clear: f64| {
        let [lo, hi] = moved(at);
        let area = [lo - clear, hi + clear];
        !ink.iter().any(|i| i.meets(area))
    };
    let usual = free(&ink, SHEET_LABEL_AT_MM, SHEET_LABEL_CLEAR_MM).then_some(SHEET_LABEL_AT_MM);
    let at = usual.or_else(|| {
        others.note_ink();
        marks(&mut others);
        ink.extend(others.take_ink());
        let room = max - label[1] - SHEET_LABEL_AT_MM;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let [cols, rows] = (room / SHEET_LABEL_STEP_MM)
            .max(DVec2::ZERO)
            .to_array()
            .map(|n| n as u32);
        let mut places = (0..=rows)
            .flat_map(|r| (0..=cols).map(move |k| DVec2::new(k.into(), r.into())))
            .map(|p| SHEET_LABEL_AT_MM + p * SHEET_LABEL_STEP_MM);
        places
            .clone()
            .find(|&at| free(&ink, at, SHEET_LABEL_CLEAR_MM))
            .or_else(|| places.find(|&at| free(&ink, at, 0.0)))
    });

    // The sheet itself: frame, crop marks, labels, neighbours.
    c.save();
    c.stroke_gray(0.6);
    c.width_mm(0.1);
    c.rect(min, max, "S");
    c.stroke_gray(0.0);
    c.fill_gray(0.0);
    marks(&mut c);
    if at.is_none() {
        // No place is free: a white ground, as under the numbers of the sizes.
        let [lo, hi] = moved(SHEET_LABEL_AT_MM);
        c.fill_gray(1.0);
        c.rect(lo, hi, "f");
        c.fill_gray(0.0);
    }
    c.text(
        Font::Bold,
        9.0,
        min + at.unwrap_or(SHEET_LABEL_AT_MM),
        Align::Left,
        0.0,
        &sheet_label_text(sheet, n, lang),
    );
    c.restore();
    if let Some(at) = square_at {
        square(&mut c, at, SQUARE_SAID);
    }
    c
}

/// What the parts of the garment have of their own, and the fold.
fn draw_own(c: &mut Canvas, info: &PieceInfo, here: [DVec2; 2]) {
    match &info.collar {
        Some(marks) if marks.own_folds() => {}
        _ => info.centre.draw(c, here),
    }
    if let Some(marks) = &info.band {
        band::draw(c, marks, here);
    }
    if let Some(marks) = &info.facing {
        facing::draw(c, marks, here);
    }
    if let Some(marks) = &info.lap {
        lap::draw(c, marks, here);
    }
    if let Some(marks) = &info.fly {
        fly::draw(c, marks, here);
    }
    flounce::draw(c, info.flounce.as_ref(), here);
    if let Some(marks) = &info.collar {
        collar_piece::draw(c, marks, here);
    }
}

/// On a sheet all inside a piece, with nothing of it drawn: whose middle it is, in grey, so that
/// the sheet is not taken for a mistake of the printer. `centre` is the middle of the sheet.
fn draw_middle(
    c: &mut Canvas,
    pieces: &[PrintPiece<'_>],
    infos: &[PieceInfo],
    centre: DVec2,
    nest: Option<&Nest<'_>>,
    lang: Lang,
) {
    let within = |i: usize| {
        let has = |piece: &PrintPiece<'_>, at: DVec2, turn: Turn| {
            centre::inside(&turned(&piece.cut_line.points, turn), centre - at)
        };
        let (at, turn) = (infos[i].at, infos[i].turn);
        has(&pieces[i], at, turn)
            || nest.is_some_and(|nest| {
                let mut each = nest.layers.iter().zip(&nest.places);
                each.any(|(layer, places)| {
                    let (piece, place) = (layer.pieces.get(i), places.get(i));
                    (piece.zip(place)).is_some_and(|(piece, place)| has(piece, place.at, turn))
                })
            })
    };
    let Some(i) = (0..pieces.len()).find(|&i| within(i)) else {
        return;
    };
    let said = match lang {
        Lang::En => "middle of the piece",
        Lang::It => "centro del pezzo",
    };
    let name = piece_name_text(pieces[i].name, i, lang);
    let line = DVec2::new(0.0, MIDDLE_PT * 1.3 / PT_PER_MM / 2.0);
    c.fill_gray(MIDDLE_GRAY);
    for (font, at, text) in [
        (Font::Bold, centre - line, name.as_str()),
        (Font::Regular, centre + line, said),
    ] {
        c.text(font, MIDDLE_PT, at, Align::Centre, 0.0, text);
    }
    c.fill_gray(0.0);
}

fn draw_piece(
    c: &mut Canvas,
    piece: &PrintPiece<'_>,
    info: &PieceInfo,
    here: [DVec2; 2],
    keep: &impl Fn(DVec2, DVec2) -> bool,
    lang: Lang,
) {
    let (at, turn) = (info.at, info.turn);
    c.round_caps();
    c.stroke_gray(0.0);

    // On the fold nothing is sewn and nothing is cut: the line of the fold is there instead.
    let off_fold = |a: DVec2, b: DVec2| keep(a, b) && !info.centre.on_fold(a, b);

    // The seam line, dashed.
    c.width_mm(SEAM_LINE_MM);
    c.dash_mm(Some(SEAM_DASH_MM));
    if info.gathers.is_empty() {
        c.polyline(&turned(&piece.piece.points, turn), at, off_fold);
    } else {
        // The gathered edges are waves, the rest of the line as it is.
        let pts = &piece.piece.points;
        let mut ranges: Vec<_> = info
            .gathers
            .iter()
            .filter_map(|(e, _)| piece.piece.edges.get(*e))
            .map(|e| e.line.start as usize..(e.line.end as usize).min(pts.len()))
            .filter(|r| r.len() >= 2)
            .collect();
        ranges.sort_by_key(|r| r.start);
        let mut cursor = 0;
        for r in ranges {
            if r.start < cursor {
                continue;
            }
            c.polyline(&turned(&pts[cursor..=r.start], turn), at, off_fold);
            c.polyline(&turned(&wavy(&pts[r.clone()]), turn), at, off_fold);
            cursor = r.end - 1;
        }
        c.polyline(&turned(&pts[cursor..], turn), at, off_fold);
    }
    // The legs of the darts that are continued through the allowance.
    for cap in &piece.cut_line.darts {
        let leg = |m: DVec2, l: DVec2| [turn.apply(m), turn.apply(l)];
        c.polyline(&leg(cap.mouth[0], cap.legs[0]), at, keep);
        c.polyline(&leg(cap.mouth[1], cap.legs[1]), at, keep);
    }
    // The fold of the dart allowance, lighter.
    c.stroke_gray(0.45);
    for cap in &piece.cut_line.darts {
        c.polyline(
            &[turn.apply(cap.fold[0]), turn.apply(cap.fold[1])],
            at,
            keep,
        );
    }
    c.stroke_gray(0.0);
    c.dash_mm(None);

    // The cutting line, in the line of its size if that is not the largest.
    let layer = info.band.as_ref().map_or(info.layer, |b| b.layer);
    if layer > 0 {
        size_dash(c, layer);
    }
    c.width_mm(CUT_MM);
    c.polyline(&turned(&piece.cut_line.points, turn), at, off_fold);
    if layer > 0 {
        c.dash_mm(None);
    }
    draw_own(c, info, here);

    // Notches: cut into the allowance or marked in the piece.
    c.width_mm(NOTCH_MM);
    c.butt_caps();
    for mark in piece.notches {
        draw_notch(c, mark, (at, turn), here);
    }
    c.round_caps();
    if let Some(mark) = info.opening {
        draw_opening(c, mark, Some(info.opening_word_mm), here, lang);
    }
    zip::draw_stops(c, info.zip_stops.iter().copied(), here);
    pocket::draw_stops(c, info.pocket_stops.iter().copied(), here);
    zip::draw_words(c, &info.zip_words, here);
    cuff::draw(c, info.cuff.as_ref(), here);

    draw_grain(
        c,
        [turn.apply(info.grain[0]), turn.apply(info.grain[1])],
        at,
        info.band.as_ref().map_or(grain_word(lang), |b| b.grain),
    );
    draw_name(c, info, here);

    c.fill_gray(0.0);
    for (centre, angle, letter) in &info.letters {
        let pad = DVec2::splat(6.0);
        if boxes_meet([*centre - pad, *centre + pad], here) {
            c.text(Font::Bold, 11.0, *centre, Align::Centre, *angle, letter);
        }
    }
    for (_, (centre, angle, words)) in &info.gathers {
        let pad = DVec2::splat(text::width(Font::Regular, 8.0, words) / PT_PER_MM / 2.0 + 2.0);
        if boxes_meet([*centre - pad, *centre + pad], here) {
            c.text(Font::Regular, 8.0, *centre, Align::Centre, *angle, words);
        }
    }
}

fn draw_notch(c: &mut Canvas, mark: &NotchMark, (at, turn): (DVec2, Turn), here: [DVec2; 2]) {
    let (a, b) = (turn.apply(mark.from) + at, turn.apply(mark.to) + at);
    if !(a.is_finite() && b.is_finite() && meets(a, b, here[0], here[1])) {
        return;
    }
    if mark.kind == NotchMarkKind::Mark {
        c.width_mm(SEAM_LINE_MM * 1.5);
    }
    c.line(a, b);
    if mark.kind == NotchMarkKind::Mark {
        c.width_mm(NOTCH_MM);
    }
}

/// The word along a grain line.
const fn grain_word(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "grainline",
        Lang::It => "drittofilo",
    }
}

/// The grain line, an arrow at each end, and `word` along it.
fn draw_grain(c: &mut Canvas, grain: [DVec2; 2], at: DVec2, word: &str) {
    let (a, b) = (grain[0] + at, grain[1] + at);
    let len = a.distance(b);
    if !(a.is_finite() && b.is_finite()) || len < 1.0 {
        return;
    }
    let dir = (b - a) / len;
    c.width_mm(GRAIN_MM);
    c.line(a, b);
    if len >= ARROW_MIN_MM {
        c.fill_gray(0.0);
        c.arrow_head(b, dir, ARROW_MM[0], ARROW_MM[1]);
        c.arrow_head(a, -dir, ARROW_MM[0], ARROW_MM[1]);
    }
    if len >= GRAIN_TEXT_MIN_MM {
        // Reads upwards, beside the line, on the side of the plane's left.
        let normal = DVec2::new(-dir.y, dir.x);
        let side = if normal.x <= 0.0 { normal } else { -normal };
        let mid = (a + b) / 2.0 + side * 2.6;
        let angle = (-dir.y).atan2(dir.x);
        let angle = if angle.sin() < 0.0 {
            angle + std::f64::consts::PI
        } else {
            angle
        };
        c.text(Font::Regular, 7.0, mid, Align::Centre, angle, word);
    }
}

/// The name, size and number of copies, on a white ground so that the grain line does not
/// run through them.
fn draw_name(c: &mut Canvas, info: &PieceInfo, here: [DVec2; 2]) {
    let Some(NameBlock {
        turn,
        centre,
        lines,
        half,
        ..
    }) = &info.name
    else {
        return;
    };
    if !boxes_meet([*centre - *half, *centre + *half], here) {
        return;
    }
    let pad = DVec2::splat(NAME_PAD_MM);
    c.fill_gray(1.0);
    c.rect(*centre - *half - pad, *centre + *half + pad, "f");
    c.fill_gray(0.0);
    let total_pt: f64 = lines.iter().map(|(_, s, _)| s * 1.3).sum();
    let mut y = centre.y - total_pt / (2.0 * PT_PER_MM);
    // Turned: the lines go down the sheet along the piece's own y axis, and read along its x.
    let (down, angle) = (
        turn.apply(DVec2::Y),
        (-turn.apply(DVec2::X).y).atan2(turn.apply(DVec2::X).x),
    );
    for (font, size, line) in lines {
        let step = size * 1.3 / PT_PER_MM;
        let (at, angle) = if *turn == Turn::None {
            (DVec2::new(centre.x, y + step / 2.0), 0.0)
        } else {
            (*centre + down * (y + step / 2.0 - centre.y), angle)
        };
        c.text(*font, *size, at, Align::Centre, angle, line);
        y += step;
    }
}

/// Crop marks on the corners of the sheet and on those of the neighbours that fall on it.
fn crop_marks(c: &mut Canvas, sheet: &Sheet, page: &PageRect) {
    let step = sheet.paper.step_mm();
    let overlap = sheet.paper.overlap_mm();
    // Along an axis: the place and whether the neighbour whose corner it is exists
    // (-1: the one before, +1: the one after, 0: this sheet).
    let axis = |min: f64, max: f64, index: u32, count: u32, step: f64| {
        let mut v = vec![(min, 0_i32), (max, 0)];
        if index > 0 {
            v.push((min + overlap, -1));
        }
        if index + 1 < count {
            v.push((min + step, 1));
        }
        v
    };
    let xs = axis(page.min.x, page.max.x, page.col, sheet.cols, step.x);
    let ys = axis(page.min.y, page.max.y, page.row, sheet.rows, step.y);
    c.width_mm(0.25);
    c.butt_caps();
    for &(x, _) in &xs {
        for &(y, _) in &ys {
            let p = DVec2::new(x, y);
            c.line(
                p - DVec2::new(CROP_ARM_MM, 0.0),
                p + DVec2::new(CROP_ARM_MM, 0.0),
            );
            c.line(
                p - DVec2::new(0.0, CROP_ARM_MM),
                p + DVec2::new(0.0, CROP_ARM_MM),
            );
        }
    }
    c.round_caps();
}

/// Which sheet is on each side, on the middle of that side.
fn neighbours(c: &mut Canvas, sheet: &Sheet, page: &PageRect) {
    let find = |row: Option<u32>, col: Option<u32>| {
        let (row, col) = (row?, col?);
        sheet
            .pages
            .iter()
            .find(|p| p.row == row && p.col == col)
            .map(sheet_label)
    };
    let mid = (page.min + page.max) / 2.0;
    c.fill_gray(0.35);
    c.stroke_gray(0.35);
    let up = find(page.row.checked_sub(1), Some(page.col));
    let down = find(Some(page.row + 1), Some(page.col));
    let left = find(Some(page.row), page.col.checked_sub(1));
    let right = find(Some(page.row), Some(page.col + 1));
    let (x_edge, y_edge) = (DVec2::X, DVec2::Y);
    if let Some(label) = left {
        let tip = DVec2::new(page.min.x + 1.5, mid.y);
        c.arrow_head(tip, -x_edge, 3.0, 1.4);
        c.text(
            Font::Regular,
            7.0,
            tip + DVec2::new(3.5, 0.0),
            Align::Left,
            0.0,
            &label,
        );
    }
    if let Some(label) = right {
        let tip = DVec2::new(page.max.x - 1.5, mid.y);
        c.arrow_head(tip, x_edge, 3.0, 1.4);
        c.text(
            Font::Regular,
            7.0,
            tip - DVec2::new(3.5, 0.0),
            Align::Right,
            0.0,
            &label,
        );
    }
    if let Some(label) = up {
        let tip = DVec2::new(mid.x, page.min.y + 1.5);
        c.arrow_head(tip, -y_edge, 3.0, 1.4);
        c.text(
            Font::Regular,
            7.0,
            tip + DVec2::new(0.0, 5.0),
            Align::Centre,
            0.0,
            &label,
        );
    }
    if let Some(label) = down {
        let tip = DVec2::new(mid.x, page.max.y - 1.5);
        c.arrow_head(tip, y_edge, 3.0, 1.4);
        c.text(
            Font::Regular,
            7.0,
            tip - DVec2::new(0.0, 5.0),
            Align::Centre,
            0.0,
            &label,
        );
    }
}

// --- The cover ------------------------------------------------------------------------------------

/// A column of lines of text going down the cover. At the bottom of the page it stops, and says
/// so, or if it `turns` it goes on at the top of a new one.
struct Flow {
    y: f64,
    limit: f64,
    cut: bool,
    turns: bool,
    /// The pages it has left behind, full.
    full: Vec<Canvas>,
}

impl Flow {
    /// The bottom margin of the pages of the cover, mm.
    const BOTTOM_MM: f64 = 12.0;
    /// Where the text starts on a page that has nothing but text, mm.
    const TOP_MM: f64 = 20.0;

    /// From `y` to `limit`; what does not fit is left out, and `cut` says it.
    fn to(y: f64, limit: f64) -> Self {
        Self {
            y,
            limit,
            cut: false,
            turns: false,
            full: Vec::new(),
        }
    }

    /// Whether `mm` more fit, on this page or on a new one.
    fn room(&mut self, c: &mut Canvas, mm: f64) -> bool {
        if self.y + mm <= self.limit {
            return true;
        }
        if self.turns {
            self.turn(c);
        } else {
            self.cut = true;
        }
        self.turns
    }

    /// Goes on at the top of a new page.
    fn turn(&mut self, c: &mut Canvas) {
        let next = text_page(c.frame.height_mm);
        self.full.push(std::mem::replace(c, next));
        self.y = Self::TOP_MM;
        self.limit = c.frame.height_mm - Self::BOTTOM_MM;
    }

    fn line(&mut self, c: &mut Canvas, font: Font, size: f64, x: f64, s: &str) -> bool {
        let step = size * 1.35 / PT_PER_MM;
        if !self.room(c, step) {
            return false;
        }
        self.y += step;
        c.text(font, size, DVec2::new(x, self.y), Align::Left, 0.0, s);
        true
    }

    /// The title of a section, on the page of the line after it.
    fn title(&mut self, c: &mut Canvas, x: f64, s: &str) {
        if self.turns {
            self.room(c, 19.0 * 1.35 / PT_PER_MM);
        }
        self.line(c, Font::Bold, 10.0, x, s);
    }

    fn gap(&mut self, mm: f64) {
        self.y += mm;
    }
}

/// An empty page of the cover, `height_mm` high.
fn text_page(height_mm: f64) -> Canvas {
    let mut c = Canvas::new(Frame {
        shift: DVec2::ZERO,
        height_mm,
    });
    c.stroke_gray(0.0);
    c.fill_gray(0.0);
    c
}

fn paper_name(paper: Paper, lang: Lang) -> &'static str {
    match (lang, paper) {
        (Lang::En, Paper::A4Tiled) => "A4 sheets to tape together",
        (Lang::En, Paper::A0) => "A0 for the copy shop",
        (Lang::It, Paper::A4Tiled) => "A4 da unire",
        (Lang::It, Paper::A0) => "A0 copisteria",
    }
}

/// The cover: one page if all fits, else as many as the text takes. Nothing of it is left out.
/// `tested`: the sheet of A0 with a test square.
#[allow(clippy::too_many_arguments)]
fn cover(
    pieces: &[PrintPiece<'_>],
    names: &[String],
    seams: &SeamTable,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    chosen: &Chosen<'_>,
    nest: Option<&Nest<'_>>,
    tested: Option<usize>,
) -> Vec<Canvas> {
    let page = |holds| {
        cover_page(
            pieces, names, seams, sheet, meta, chosen, nest, tested, holds,
        )
    };
    let (first, left, _) = page(Holds::All);
    if left == Left::Nothing {
        return vec![first];
    }
    let x = COVER_MARGIN_MM;
    let (mut c, mut left, mut flow) = page(Holds::Fabric);
    let fabric_left = left == Left::Fabric;
    if fabric_left {
        (c, left, flow) = page(Holds::Pieces);
    }
    flow.turns = true;
    if flow.full.is_empty() {
        flow.turn(&mut c);
    }
    if fabric_left {
        fabric(
            &mut c, pieces, names, seams, meta, chosen, &mut flow, x, nest,
        );
    }
    if left != Left::Nothing {
        let bands = band::of_sizes(meta, nest);
        fly::section(&mut c, meta, nest, chosen, &mut flow, x, 0.0);
        let under = fly::under_band(meta, nest);
        band::section(&mut c, &bands, under, &mut flow, x, 0.0, meta.lang);
        elastic::section(&mut c, &bands, &mut flow, x, 0.0, meta.lang);
        let facings = facing::of_sizes(meta, nest);
        facing::section(&mut c, &facings, pieces, &mut flow, x, 0.0, meta.lang);
        lap::section(&mut c, pieces, seams, meta, nest, &mut flow, x, 0.0);
        collar_text::section(&mut c, meta, nest, &mut flow, x, 0.0);
        cuff::section(&mut c, meta, nest, &mut flow, x, 0.0);
        let pockets = pocket::of_sizes(meta, nest);
        pocket::section(
            &mut c, &pockets, meta.slits, names, &mut flow, x, 0.0, meta.lang,
        );
        flounce::section(&mut c, meta, nest, &mut flow, x, 0.0);
    }
    let slits = slits_of(pieces, meta, nest);
    let of = (pieces, nest);
    slit::section(&mut c, &slits, seams, names, of, &mut flow, x, meta.lang);
    sewing_part(
        &mut c, pieces, names, seams, meta, chosen, &mut flow, x, nest,
    );
    let mut pages = flow.full;
    pages.push(c);
    pages
}

/// What the first page of the cover holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holds {
    All,
    /// All but the seams: it says where they are.
    Fabric,
    /// Not even the fabric, the zips and the borders: many sizes, with a long list of pieces,
    /// which goes on on the next page if it has to.
    Pieces,
}

/// What did not fit on the first page of the cover: the first thing of these.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Left {
    Nothing,
    /// The fabric, or what comes with it.
    Fabric,
    /// What comes after it.
    After,
}

/// The first page of the cover, what did not fit, and where its text ends.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn cover_page(
    pieces: &[PrintPiece<'_>],
    names: &[String],
    seams: &SeamTable,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    chosen: &Chosen<'_>,
    nest: Option<&Nest<'_>>,
    tested: Option<usize>,
    holds: Holds,
) -> (Canvas, Left, Flow) {
    let sewing = holds == Holds::All;
    let paper = sheet.paper;
    let mut c = Canvas::new(Frame {
        shift: DVec2::ZERO,
        height_mm: COVER_PAPER.page_mm().y,
    });
    let x0 = COVER_MARGIN_MM;
    c.stroke_gray(0.0);
    c.fill_gray(0.0);

    // Title and what it is.
    let title_size = {
        let w = text::width(Font::Bold, 22.0, meta.title) / PT_PER_MM;
        if w > COVER_WIDTH_MM {
            22.0 * COVER_WIDTH_MM / w
        } else {
            22.0
        }
    };
    c.text(
        Font::Bold,
        title_size,
        DVec2::new(x0, 25.0),
        Align::Left,
        0.0,
        meta.title,
    );
    let count = sheet.pages.len();
    // On A0 the pages of the cover are not of them.
    let sheets = match (meta.lang, paper) {
        (Lang::En, Paper::A4Tiled) => format!("{count} {}", lang::pick(count, "sheet", "sheets")),
        (Lang::En, Paper::A0) => format!("{count} A0 {}", lang::pick(count, "sheet", "sheets")),
        (Lang::It, Paper::A4Tiled) => format!("{count} {}", lang::pick(count, "foglio", "fogli")),
        (Lang::It, Paper::A0) => format!("{count} {} A0", lang::pick(count, "foglio", "fogli")),
    };
    // The body of a single size: those of a nested print are in the section of the sizes.
    let body = match (nest, meta.body) {
        (None, [body]) => measures::line(body, meta.lang),
        _ => None,
    };
    let sub = format!(
        "{} \u{B7} {} \u{B7} {}",
        meta.size_label,
        paper_name(paper, meta.lang),
        sheets
    );
    c.text(
        Font::Regular,
        11.0,
        DVec2::new(x0, if body.is_some() { 32.0 } else { 34.0 }),
        Align::Left,
        0.0,
        &sub,
    );
    if let Some(said) = &body {
        let at = DVec2::new(x0, 36.8);
        c.text(Font::Regular, 10.0, at, Align::Left, 0.0, said);
    }
    let entry_mm = if body.is_some() { 41.5 } else { ENTRY_MM };
    entry::line(&mut c, meta, chosen, nest, seams, DVec2::new(x0, entry_mm));

    // The instruction and the test square.
    let mut flow = Flow::to(42.0, 62.0);
    for line in text::wrap(
        Font::Bold,
        10.5,
        COVER_WIDTH_MM * PT_PER_MM,
        &scale_text(paper, tested, meta.lang),
    ) {
        flow.line(&mut c, Font::Bold, 10.5, x0, &line);
    }
    let top = 64.0;
    let of = match (paper, meta.lang) {
        (Paper::A0, Lang::En) => "(only for these A4 pages)",
        (Paper::A0, Lang::It) => "(solo per queste pagine A4)",
        (Paper::A4Tiled, _) => "(100 mm \u{D7} 100 mm)",
    };
    square(&mut c, DVec2::new(x0, top), of);

    // Next to the square: the map of the sheets, or the pieces.
    let side_x = x0 + TEST_SQUARE_MM + 8.0;
    let side_w = COVER_MARGIN_MM + COVER_WIDTH_MM - side_x;
    let bottom = COVER_PAPER.page_mm().y - Flow::BOTTOM_MM;
    let mut below = Flow::to(top + TEST_SQUARE_MM + 6.0, bottom);
    below.turns = holds == Holds::Pieces;
    let of = (pieces, meta, nest);
    if paper == Paper::A4Tiled && !sheet.pages.is_empty() {
        map(
            &mut c,
            pieces,
            sheet,
            DVec2::new(side_x, top),
            DVec2::new(side_w, TEST_SQUARE_MM),
            meta.lang,
        );
        joining_text(&mut c, &mut below, x0, meta.lang);
        below.gap(3.0);
        piece_list(&mut c, of, names, &mut below, x0, COVER_WIDTH_MM, meta.lang);
    } else {
        if count > 0 {
            copy_shop_text(&mut c, count, &mut below, x0, meta.lang);
            below.gap(3.0);
        }
        let mut side = Flow::to(top - 4.0, top + TEST_SQUARE_MM);
        let before = c.buf.len();
        piece_list(&mut c, of, names, &mut side, side_x, side_w, meta.lang);
        if side.cut {
            // Too long for beside the square: under it, all across.
            c.buf.truncate(before);
            piece_list(&mut c, of, names, &mut below, x0, COVER_WIDTH_MM, meta.lang);
        }
    }
    below.gap(3.0);
    if let Some(nest) = nest {
        size_legend(&mut c, nest, meta.body, &mut below, x0, meta.lang);
        below.gap(3.0);
    }
    if holds != Holds::Pieces {
        fabric(
            &mut c, pieces, names, seams, meta, chosen, &mut below, x0, nest,
        );
    }
    let fabric_cut = below.cut;
    if sewing {
        // Otherwise on the next page, before the seams: there is always room there.
        let slits = slits_of(pieces, meta, nest);
        let of = (pieces, nest);
        slit::section(&mut c, &slits, seams, names, of, &mut below, x0, meta.lang);
    }
    // With the seams on the next page the band is there too if it does not fit here.
    // So are the facings, and then the band with them: never half here and all there.
    let bands = band::of_sizes(meta, nest);
    let facings = facing::of_sizes(meta, nest);
    let pockets = pocket::of_sizes(meta, nest);
    let laps = lap::of_sizes(meta, nest);
    if holds == Holds::Pieces {
        below.cut = true;
    } else {
        let after_mm = if sewing { 0.0 } else { 12.0 };
        let before = (c.buf.len(), below.y);
        let whole = !below.cut;
        fly::section(&mut c, meta, nest, chosen, &mut below, x0, after_mm);
        let under = fly::under_band(meta, nest);
        band::section(&mut c, &bands, under, &mut below, x0, after_mm, meta.lang);
        elastic::section(&mut c, &bands, &mut below, x0, after_mm, meta.lang);
        facing::section(
            &mut c, &facings, pieces, &mut below, x0, after_mm, meta.lang,
        );
        lap::section(&mut c, pieces, seams, meta, nest, &mut below, x0, after_mm);
        collar_text::section(&mut c, meta, nest, &mut below, x0, after_mm);
        cuff::section(&mut c, meta, nest, &mut below, x0, after_mm);
        pocket::section(
            &mut c, &pockets, meta.slits, names, &mut below, x0, after_mm, meta.lang,
        );
        flounce::section(&mut c, meta, nest, &mut below, x0, after_mm);
        if whole && below.cut {
            c.buf.truncate(before.0);
            below.y = before.1;
        }
    }
    if sewing {
        sewing_part(
            &mut c, pieces, names, seams, meta, chosen, &mut below, x0, nest,
        );
    } else if below.full.is_empty() {
        // Without room for both lines, the one that says where they are. (Without waistbands,
        // facings and pockets the title alone, as it always was: those prints keep their bytes.)
        let both = below.y + 19.0 * 1.35 / PT_PER_MM <= below.limit;
        let fits = below.y + 9.0 * 1.35 / PT_PER_MM <= below.limit;
        let bare = bands.iter().all(|(_, of)| **of == Bands::NONE)
            && facings.iter().all(|(_, of)| **of == Facings::NONE)
            && pockets.iter().all(|(_, of)| **of == Pockets::NONE)
            && laps.iter().all(|(_, of)| **of == Laps::NONE)
            && fly::none(meta, nest)
            && collar::none(meta, nest)
            && flounce::none(meta, nest);
        if both || bare && !below.turns {
            below.line(
                &mut c,
                Font::Bold,
                10.0,
                x0,
                seams_title(None, meta.lang).as_str(),
            );
        }
        let said = match (meta.lang, holds == Holds::Pieces) {
            (Lang::En, true) => {
                "How much fabric you need and the order of sewing are on the next page."
            }
            (Lang::En, false) => "The order of sewing is on the next page.",
            (Lang::It, true) => {
                "Quanta tela serve e l'ordine in cui cucire sono nella pagina dopo questa."
            }
            (Lang::It, false) => "L'ordine in cui cucire \u{E8} nella pagina dopo questa.",
        };
        // Never on the page after itself.
        if fits || !below.turns {
            below.line(&mut c, Font::Regular, 9.0, x0, said);
        }
    }
    let left = match (fabric_cut, below.cut) {
        (true, _) => Left::Fabric,
        (false, true) => Left::After,
        (false, false) => Left::Nothing,
    };
    (c, left, below)
}

/// How the sheets of A4 are joined, on the cover.
fn joining_text(c: &mut Canvas, flow: &mut Flow, x: f64, lang: Lang) {
    let (title, said) = match lang {
        Lang::En => (
            "How to join the sheets",
            "Cut every sheet along its frame. Lay each sheet over the edge of the one before it, so \
             that the small crosses and the lines of the pattern match, then tape them together. \
             Follow the numbers on the sheet plan: row by row, from left to right.",
        ),
        Lang::It => (
            "Come unire i fogli",
            "Ritaglia lungo la cornice di ogni foglio. Appoggia ogni foglio sul precedente \
             facendo coincidere i crocini e le linee, poi incolla. Segui la numerazione \
             dello schema: prima per righe, da sinistra a destra.",
        ),
    };
    flow.title(c, x, title);
    for line in text::wrap(Font::Regular, 9.0, COVER_WIDTH_MM * PT_PER_MM, said) {
        flow.line(c, Font::Regular, 9.0, x, &line);
    }
}

/// What to measure before cutting. The sheets of A0 are printed by themselves, and the square of
/// the cover says nothing of them: they have their own, on sheet `tested`, or at least their frame.
fn scale_text(paper: Paper, tested: Option<usize>, lang: Lang) -> String {
    let frame = Paper::A0.printable_mm();
    let (wide, high) = (lang::cm(frame.x, lang), lang::cm(frame.y, lang));
    match lang {
        Lang::En => {
            let what = match (paper, tested) {
                (Paper::A4Tiled, _) => {
                    "Measure this square: each side must be 10 cm long.".to_owned()
                }
                (Paper::A0, Some(0)) => {
                    "Before you cut, measure the square on the first A0 sheet: \
                                         each side must be 10 cm long."
                        .to_owned()
                }
                (Paper::A0, Some(n)) => format!(
                    "Before you cut, measure the square on A0 sheet number {}: each side must be \
                     10 cm long.",
                    n + 1
                ),
                (Paper::A0, None) => format!(
                    "Before you cut, measure the grey frame of the A0 sheet: it must be {wide} by \
                     {high}."
                ),
            };
            format!("Print at 100% (actual size), not fitted to the page. {what}")
        }
        Lang::It => {
            let what = match (paper, tested) {
                (Paper::A4Tiled, _) => {
                    "Misura questo quadrato: deve essere di 10 cm per lato.".to_owned()
                }
                (Paper::A0, Some(0)) => {
                    "Prima di tagliare misura il quadrato sul primo foglio A0: \
                                         deve essere di 10 cm per lato."
                        .to_owned()
                }
                (Paper::A0, Some(n)) => format!(
                    "Prima di tagliare misura il quadrato sul foglio A0 numero {}: deve essere di \
                     10 cm per lato.",
                    n + 1
                ),
                (Paper::A0, None) => format!(
                    "Prima di tagliare misura la cornice grigia del foglio A0: deve essere di \
                     {wide} per {high}."
                ),
            };
            format!("Stampa al 100% (dimensioni reali), senza adattare alla pagina. {what}")
        }
    }
}

/// Which pages go to the copy shop, on the cover of a print on A0.
fn copy_shop_text(c: &mut Canvas, sheets: usize, flow: &mut Flow, x: f64, lang: Lang) {
    let (title, said) = match lang {
        Lang::En => {
            let last = if sheets == 1 {
                "the last sheet of this PDF".to_owned()
            } else {
                format!("the last {sheets} sheets of this PDF")
            };
            let said = format!(
                "These instructions are on A4 pages: you can print them at home. Take the pattern \
                 to the copy shop: it is {last}. It must be printed on A0 paper, at 100%."
            );
            ("How to print", said)
        }
        Lang::It => {
            let last = if sheets == 1 {
                "l'ultimo foglio di questo PDF".to_owned()
            } else {
                format!("gli ultimi {sheets} fogli di questo PDF")
            };
            let said = format!(
                "Queste istruzioni sono in A4: puoi stamparle a casa. In copisteria porta il \
                 cartamodello, cio\u{E8} {last}: su carta A0, al 100%."
            );
            ("Come stampare", said)
        }
    };
    flow.title(c, x, title);
    let width = COVER_WIDTH_MM * PT_PER_MM;
    for line in text::wrap(Font::Regular, 9.0, width, &said) {
        flow.line(c, Font::Regular, 9.0, x, &line);
    }
}

/// The fabric and the zips to buy, and how the borders are finished.
#[allow(clippy::too_many_arguments)]
fn fabric(
    c: &mut Canvas,
    pieces: &[PrintPiece<'_>],
    names: &[String],
    seams: &SeamTable,
    meta: &PrintMeta<'_>,
    chosen: &Chosen<'_>,
    flow: &mut Flow,
    x: f64,
    nest: Option<&Nest<'_>>,
) {
    let rings = flounce::rings(meta, nest);
    let laid = &flounce::as_one(names, &rings, meta.lang);
    let fly = edging::has_fly(meta);
    if let Some(nest) = nest {
        nested_fabric_lines(c, meta, nest, fly, (laid, rings), flow, x);
    } else {
        let strips: Vec<Strip> = strips_to_cut(meta.edging, fly).collect();
        let (bands, extra) = (meta.bands.part_count(), collar::part_count(meta, None));
        let of = (pieces, [extra, bands], strips.as_slice());
        fabric_lines(c, of, (laid, rings), waists(meta, None), flow, x, meta.lang);
    }
    flow.gap(3.0);
    interfacing::section(c, pieces, meta, nest, flow, x);
    edging::section(c, meta, nest, flow, x);
    zip::section(c, chosen, seams, names, flow, x, meta.lang);
    let found = found_zips(pieces, seams, meta, chosen, nest);
    zip::section(c, &Chosen::of(&found), seams, names, flow, x, meta.lang);
}

/// The openings of each size, from the largest; those of no size, alone.
fn openings_of<'a>(
    meta: &PrintMeta<'a>,
    nest: Option<&Nest<'a>>,
) -> Vec<(Option<u32>, &'a [Opening])> {
    match nest {
        Some(nest) => {
            let sizes = nest.sizes.iter().map(|&size| Some(size));
            sizes.zip(nest.openings.iter().copied()).collect()
        }
        None => vec![(None, meta.openings)],
    }
}

/// The zip for the opening found by itself ([`zip::found`]), without a zip of the user.
fn found_zips(
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    meta: &PrintMeta<'_>,
    chosen: &Chosen<'_>,
    nest: Option<&Nest<'_>>,
) -> Vec<(Option<u32>, Zips)> {
    if !chosen.is_empty() {
        return Vec::new();
    }
    let mut found = zip::found(&openings_of(meta, nest), seams);
    for (_, zips) in &mut found {
        // The opening starts at a free border: what is sewn across it is at its bottom.
        let held = sewn_across(pieces, seams, &zips.edges);
        for zip in &mut zips.zips {
            zip.stops[1] |= held;
        }
    }
    found
}

/// Whether a seam arrives at an end of the edges `open`: one that is not of them, nor a dart.
fn sewn_across(pieces: &[PrintPiece<'_>], seams: &SeamTable, open: &[ZipEdge]) -> bool {
    let is_open = |piece, edge| open.iter().any(|o| (o.piece, o.edge) == (piece, edge));
    let sewn = |piece, edge| {
        let joins = seams.seams.iter().filter(|s| s.kind == SeamKind::Join);
        let mut sides = joins.flat_map(|s| &s.sides);
        sides.any(|s| (s.piece, s.edge) == (piece, edge))
    };
    open.iter().any(|o| {
        let count = pieces
            .get(o.piece as usize)
            .map_or(0, |p| p.piece.edges.len());
        let count = u32::try_from(count).unwrap_or(0);
        count > 0
            && [o.edge + 1, o.edge + count - 1]
                .map(|edge| edge % count)
                .into_iter()
                .any(|edge| !is_open(o.piece, edge) && sewn(o.piece, edge))
    })
}

/// Whether each size has a hem that the step of the hems sews: those with an elastic have their own.
fn hems_of(
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) -> Vec<(Option<u32>, bool)> {
    let flounced = !flounce::none(meta, nest);
    let one = |(k, (size, bands)): (usize, (Option<u32>, &Bands))| {
        let (own, hem) = nest.map_or((pieces, meta.hem), |n| (n.layers[k].pieces, n.hems[k]));
        let hem = elastic::other_hem(hem, own, seams, bands, flounced);
        (size, hem)
    };
    let sizes = band::of_sizes(meta, nest);
    sizes.into_iter().enumerate().map(one).collect()
}

/// The seams with the order of sewing: the end of the cover.
#[allow(clippy::too_many_arguments)]
fn sewing_part(
    c: &mut Canvas,
    pieces: &[PrintPiece<'_>],
    names: &[String],
    seams: &SeamTable,
    meta: &PrintMeta<'_>,
    chosen: &Chosen<'_>,
    flow: &mut Flow,
    x: f64,
    nest: Option<&Nest<'_>>,
) {
    let of = nest.and_then(|n| n.sizes.first().copied());
    let openings = openings_of(meta, nest);
    let gathered = |piece: u32, edge: u32| {
        let of = pieces.get(piece as usize).map(|p| p.gather);
        of.is_some_and(|g| matches!(g.get(edge as usize), Some(Some(_))))
    };
    let found = found_zips(pieces, seams, meta, chosen, nest);
    let mut bands: Vec<String> = zip::found_step(&Chosen::of(&found), meta.lang)
        .into_iter()
        .collect();
    let found_zip = !bands.is_empty();
    let faced = lap::Faced::new(pieces, seams, meta, nest);
    let caught = faced.caught();
    let ways = band::of_sizes(meta, nest);
    let hems = hems_of(pieces, seams, meta, nest);
    let crotch = seams.crotch_line(|p| Some(pieces.get(p as usize)?.piece));
    let order = steps_in_order(seams, &hems, &caught, crotch);
    let late = found_zip || (order.1).is_some_and(|first| zip::any_after(chosen, &order.0, first));
    let facings = facing::of_sizes(meta, nest);
    let mut before_caught = Vec::new();
    if !caught.is_empty() && late {
        let halves = facing::halves(&facings, &faced, meta.lang);
        before_caught.extend(halves.before);
        bands.extend(halves.after);
    } else {
        let zip = if found_zip || !chosen.is_empty() {
            facing::ZipAt::Done
        } else {
            facing::ZipAt::Nowhere
        };
        let garment = facing::Sewn { zip, some: false };
        let said = facing::steps(&facings, garment, &faced, meta.lang);
        if caught.is_empty() {
            bands.extend(said);
        } else {
            before_caught.extend(said);
        }
    }
    if !caught.is_empty() {
        before_caught.extend(faced.overlap_step(meta.lang));
    }
    bands.extend(lap::crossed_step(pieces, meta, nest));
    bands.extend(open_centre_steps(pieces, meta, nest));
    bands.extend(collar_text::steps(meta, nest, gathered));
    bands.extend(edging::steps(meta, nest));
    let under = fly::under_band(meta, nest);
    bands.extend(band::steps(&ways, under, gathered, meta.lang));
    bands.extend(elastic::waist_steps(&ways, meta.lang));
    bands.extend(cuff::steps(meta, nest, names, gathered));
    let mut band_lines = band::seam_lines(meta.bands, nest, names, meta.lang);
    band_lines.extend(facing::seam_lines(meta.facings, names, meta.lang));
    band_lines.extend(lap::seam_lines(meta, nest, names));
    band_lines.extend(pocket::seam_lines(meta.pockets, names, meta.lang));
    band_lines.extend(fly::seam_lines(meta, nest, pieces, names));
    band_lines.extend(collar_text::seam_lines(pieces, meta, nest, names));
    band_lines.extend(flounce::seam_lines(meta, nest, names));
    let mut sewing = Sewing {
        names,
        presses: dart_presses(pieces, seams),
        crotch,
        elastic: elastic_step(pieces, names, meta, nest),
        clipped: nest.map_or_else(
            || clipped(&[pieces], seams),
            |n| {
                clipped(
                    &n.layers.iter().map(|l| l.pieces).collect::<Vec<_>>(),
                    seams,
                )
            },
        ),
        hems,
        openings: &openings,
        zips: chosen,
        fly: fly::steps(meta, nest, chosen),
        slits: &slits_of(pieces, meta, nest),
        bands,
        band_lines,
        pockets: pocket::steps(
            meta.pockets,
            (pieces, names),
            seams,
            nest.is_some(),
            meta.lang,
        ),
        flounce: flounce::steps(meta, nest, (pieces, names), seams),
        elastic_hems: elastic::hem_steps(&ways, pieces, names, meta.lang),
        last: lap::steps(meta, nest),
        cuffs: ways,
        caught,
        before_caught,
    };
    seam_list(c, pieces, names, seams, &mut sewing, flow, x, of, meta.lang);
}

/// The opening left to put the garment on (D116) at every size of the print, by the sizes where
/// the same seams stay open: each such group reads its own steps.
struct OpenCentres<'a> {
    groups: Vec<OpenCentre<'a>>,
}

struct OpenCentre<'a> {
    sizes: Vec<(Option<u32>, &'a [Opening])>,
    /// Its first step, which says the opening, is said.
    introduced: bool,
}

impl<'a> OpenCentres<'a> {
    fn new(openings: &[(Option<u32>, &'a [Opening])]) -> Self {
        let runs = |of: &[Opening]| -> Vec<(u32, bool, bool)> {
            of.iter().map(|o| (o.run, o.whole, o.back)).collect()
        };
        let mut groups: Vec<OpenCentre<'a>> = Vec::new();
        for &(size, of) in openings {
            let same = groups.iter_mut().find(|g| runs(g.sizes[0].1) == runs(of));
            if let Some(group) = same {
                group.sizes.push((size, of));
            } else {
                groups.push(OpenCentre {
                    sizes: vec![(size, of)],
                    introduced: false,
                });
            }
        }
        Self { groups }
    }

    /// The step `group`, which joins the halves; `plain` at the sizes that sew it whole.
    fn close_text(&mut self, group: &[SeamStep], plain: &str, lang: Lang) -> String {
        let mut each = Vec::new();
        for of in &mut self.groups {
            let mut runs = of.sizes[0].1.iter();
            let said = match runs.find(|o| o.run == group[0].seams.start) {
                Some(o) => {
                    let intro = !std::mem::replace(&mut of.introduced, true);
                    close_open_text(group, &of.sizes, *o, intro, lang)
                }
                None => plain.to_owned(),
            };
            each.extend(of.sizes.iter().map(|&(size, _)| (size, said.clone())));
        }
        zip::by_sizes(each.into_iter(), lang)
    }
}

/// A step that joins the halves along the centre left open to put the garment on (D116),
/// `o` its opening in the first size: sewn from below up to the mark of the opening, open
/// above it for the zip; or, a run all above the hips, not sewn. `openings` are those of
/// every size that opens as it does, from the largest (no size: the one of the print). The first such step in the
/// order of sewing (`intro`) says the opening, with all it takes of the centre; the others
/// say only their own run (N4 of the review M5-2).
fn close_open_text(
    group: &[SeamStep],
    openings: &[(Option<u32>, &[Opening])],
    o: Opening,
    intro: bool,
    lang: Lang,
) -> String {
    let first = openings.first().map_or(&[][..], |(_, of)| *of);
    let marked = first.iter().any(|o| !o.whole);
    let nested = !matches!(openings, [(None, _)]);
    // Whole centimetres, at least one: the mark says the exact place.
    let amounts = |of: &dyn Fn(&[Opening]) -> Option<f64>| {
        let cm = |mm: f64| {
            #[allow(clippy::cast_possible_truncation)]
            let cm = (mm / 10.0).round().max(1.0) as i64;
            format!("{cm} cm")
        };
        let each = openings.iter();
        let each = each.map(|(size, ofs)| (*size, of(ofs).map_or_else(|| "?".to_owned(), cm)));
        amounts_text(each, lang).0
    };
    let words = OpenWords {
        pairs: letters_text(group, true, lang),
        letters: letters_text(group, false, lang),
        this: amounts(&|ofs| ofs.iter().find(|x| x.run == o.run).map(|x| x.open_mm)),
        total: amounts(&|ofs| ofs.first().map(|x| x.total_mm)),
        several: group.iter().map(|s| s.seams.len()).sum::<usize>() > 1,
        back: o.back,
        nested,
    };
    let what = match (first.len() <= 1, intro, o.whole) {
        (true, _, true) => OpenStep::AllOpen,
        (true, _, false) => OpenStep::OpenAbove,
        (false, true, whole) => OpenStep::First { marked, whole },
        (false, false, true) => OpenStep::NextOpen,
        (false, false, false) => OpenStep::NextOpenAbove,
    };
    match lang {
        Lang::En => words.english(what),
        Lang::It => words.italian(what),
    }
}

/// What a step along a centre left open says.
#[derive(Clone, Copy)]
enum OpenStep {
    /// The only one: none of it is sewn.
    AllOpen,
    /// The only one: sewn up to the mark.
    OpenAbove,
    /// The first of several, which says the opening: whether it ends at a mark, and whether this
    /// run is all open.
    First { marked: bool, whole: bool },
    /// Another, all open.
    NextOpen,
    /// Another, sewn up to the mark.
    NextOpenAbove,
}

/// The facts of [`close_open_text`], as they are written in either language.
struct OpenWords {
    /// "C to C" and "C" of the seams of the step, and whether they are more than one.
    pairs: String,
    letters: String,
    several: bool,
    /// How much of this run stays open, and of the whole centre.
    this: String,
    total: String,
    back: bool,
    /// Several sizes, each with its mark.
    nested: bool,
}

impl OpenWords {
    fn english(&self, what: OpenStep) -> String {
        let Self {
            pairs,
            letters,
            this,
            total,
            ..
        } = self;
        let centre = if self.back {
            "centre back"
        } else {
            "centre front"
        };
        // The word is beside the circle of the largest size alone.
        let mark = if self.nested {
            "the opening circle for your size"
        } else {
            "the circle marked \"opening\""
        };
        // `this` is measured on the seam, `total` from the top of the garment.
        let seam = if self.several {
            "these seams"
        } else {
            "this seam"
        };
        let all = if self.nested {
            format!("in all: {total}")
        } else {
            format!("{total} in all")
        };
        // With another seam of the opening above it, the two tops are not the same.
        let top = match what {
            OpenStep::AllOpen | OpenStep::OpenAbove => seam.to_owned(),
            _ => format!("{seam}, not from the top of the garment"),
        };
        let sew = if self.nested {
            format!(
                "Join the two halves: sew {pairs} from the bottom up to {mark} (from the top of \
                 {top}: {this})."
            )
        } else {
            format!(
                "Join the two halves: sew {pairs} from the bottom up to {mark} ({this} from the \
                 top of {top})."
            )
        };
        match what {
            OpenStep::AllOpen => format!(
                "Do not sew the {centre} ({letters}): it stays open so that you can put the garment \
                 on. The fastening goes there."
            ),
            OpenStep::OpenAbove => format!(
                "{sew} Above it the {centre} stays open so that you can put the garment on: the zip \
                 goes there."
            ),
            OpenStep::First { marked, whole } => {
                let head = if marked {
                    format!(
                        "The {centre} stays open from the finished top edge of the garment down to \
                         {mark} ({all}), so that you can put the garment on: the zip goes \
                         there."
                    )
                } else {
                    format!(
                        "The {centre} stays open so that you can put the garment on: the fastening \
                         goes there."
                    )
                };
                if whole {
                    format!("{head} Do not sew {letters}.")
                } else {
                    format!("{head} {sew}")
                }
            }
            OpenStep::NextOpen if self.several => {
                format!("Do not sew {letters}: they are part of the same opening.")
            }
            OpenStep::NextOpen => {
                format!("Do not sew {letters}: it is part of the same opening.")
            }
            OpenStep::NextOpenAbove => {
                format!(
                    "{sew} Leave it open above the circle: that is the rest of the same opening."
                )
            }
        }
    }

    fn italian(&self, what: OpenStep) -> String {
        let Self {
            pairs,
            letters,
            this,
            total,
            ..
        } = self;
        let side = if self.back { "dietro" } else { "davanti" };
        let mark = if self.nested {
            "al cerchietto dell'apertura della tua taglia"
        } else {
            "al cerchietto con scritto \u{AB}apertura\u{BB}"
        };
        let seam = if self.several {
            "queste cuciture"
        } else {
            "questa cucitura"
        };
        let all = if self.nested {
            format!("in tutto: {total}")
        } else {
            format!("{total} in tutto")
        };
        let not = match what {
            OpenStep::AllOpen | OpenStep::OpenAbove => "",
            _ => ", non dall'alto del capo",
        };
        let sew = format!(
            "Unisci le due met\u{E0}: cuci {pairs} dal basso fino {mark} (a {this} dalla cima di \
             {seam}{not})"
        );
        match what {
            OpenStep::AllOpen => format!(
                "Il centro {side} ({letters}) non si cuce: resta aperto per infilare il capo, \
                 l\u{EC} va la chiusura."
            ),
            OpenStep::OpenAbove => format!(
                "{sew}. Pi\u{F9} su il centro {side} resta aperto per infilare il capo: l\u{EC} va la \
                 cerniera."
            ),
            OpenStep::First { marked, whole } => {
                let head = if marked {
                    format!(
                        "Il centro {side} resta aperto dal bordo finito in alto del capo fino {mark} \
                         ({all}), per infilare il capo: l\u{EC} va la cerniera."
                    )
                } else {
                    format!(
                        "Il centro {side} resta aperto per infilare il capo: l\u{EC} va la chiusura."
                    )
                };
                if whole {
                    format!("{head} Non cucire {letters}.")
                } else {
                    format!("{head} {sew}.")
                }
            }
            OpenStep::NextOpen if self.several => {
                format!("Non cucire {letters}: fanno parte dell'apertura detta prima.")
            }
            OpenStep::NextOpen => {
                format!("Non cucire {letters}: fa parte dell'apertura detta prima.")
            }
            OpenStep::NextOpenAbove => {
                format!(
                    "{sew}. Pi\u{F9} su resta aperta: \u{E8} il resto dell'apertura detta prima."
                )
            }
        }
    }
}

/// `amount` with the size it is of, in a list of all: "20 cm for size IT 46".
fn for_size(amount: &str, size: u32, lang: Lang) -> String {
    match lang {
        Lang::En => format!("{amount} for size IT {size}"),
        Lang::It => format!("{amount} per la {size}"),
    }
}

/// An amount of every size: alone if they all have the same, else each with its sizes, "2.2 m for
/// sizes IT 38 and 40; 2.6 m for size IT 42" (no size: the one of the print).
fn amounts_text(each: impl Iterator<Item = (Option<u32>, String)>, lang: Lang) -> (String, bool) {
    let groups = zip::groups(each);
    if let [(_, said)] = groups.as_slice() {
        return (said.clone(), true);
    }
    // A group of sizes is a list itself.
    let grouped = groups.iter().any(|(sizes, _)| sizes.len() > 1);
    let each = groups
        .iter()
        .map(|(sizes, said)| match (sizes.as_slice(), lang) {
            ([size], _) => for_size(said, *size, lang),
            (sizes, Lang::En) => format!("{said} for {}", zip::sizes_text(sizes, lang)),
            (sizes, Lang::It) => format!("{said} per le {}", zip::sizes_text(sizes, lang)),
        });
    let each: Vec<String> = each.collect();
    let said = if grouped {
        each.join("; ")
    } else {
        lang::list(&each, lang)
    };
    (said, false)
}

/// The fabric to buy (D113): its length on a fabric 140 cm high, folded in two along its
/// length, the grain of every piece along it; the last `bands` pieces, those of the
/// waistbands, along it or across it; the `strips` of the other borders on what is left. Nothing if it cannot be said.
fn fabric_lines(
    c: &mut Canvas,
    (pieces, [collars, bands], strips): (&[PrintPiece<'_>], [usize; 2], &[Strip]),
    (names, rings): (&[String], Range<u32>),
    across: Across,
    flow: &mut Flow,
    x: f64,
    lang: Lang,
) {
    if pieces.is_empty() {
        return;
    }
    let mut ws = FabricLayout::new();
    let need = collar::fabric_need(pieces, [collars, bands], strips, &mut ws);
    let open = OnOpen::of(&ws, pieces, &rings);
    let Some(said) = fabric_sentence(need, &open, names, across, lang) else {
        return;
    };
    fabric_paragraph(c, &said, flow, x, lang);
}

fn fabric_paragraph(c: &mut Canvas, said: &str, flow: &mut Flow, x: f64, lang: Lang) {
    let title = match lang {
        Lang::En => "Fabric",
        Lang::It => "Tela",
    };
    flow.title(c, x, title);
    for part in text::wrap(Font::Regular, 9.0, COVER_WIDTH_MM * PT_PER_MM, said) {
        if !flow.line(c, Font::Regular, 9.0, x, &part) {
            return;
        }
    }
}

/// The start of the sentence of the fabric: the length every size takes ([`amounts_text`]), with what
/// it holds besides the pieces (`FabricNeed::margin_mm`, M3 of the review of M5).
fn fabric_head((long, one): (String, bool), lang: Lang) -> String {
    let width = fabric_width_text();
    match lang {
        Lang::En if one => format!(
            "You need {long} of fabric {width} wide. This includes an allowance for shrinkage."
        ),
        Lang::En => format!(
            "You need fabric {width} wide: {long}. This includes an allowance for shrinkage."
        ),
        Lang::It if one => {
            format!("Ti serve {long} di tela alta {width}, compreso un margine per il lavaggio:")
        }
        Lang::It => {
            format!("Ti serve tela alta {width}: {long}, compreso un margine per il lavaggio.")
        }
    }
}

/// `head` and what follows it, which starts with a capital after a full stop.
fn after_head(head: &str, said: &str) -> String {
    if head.ends_with('.') {
        format!("{head} {}", band::capital(said))
    } else {
        format!("{head} {said}")
    }
}

/// How the pieces lie on fabric folded all along.
const fn folded_words(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "Fold it in half lengthwise and lay the pieces on it with the grainline along the \
             length of the fabric."
        }
        Lang::It => {
            "piegala in due per il lungo e appoggia i pezzi con il drittofilo nel senso della \
             lunghezza."
        }
    }
}

fn fabric_width_text() -> String {
    format!("{} cm", (FABRIC_WIDTH_MM / 10.0).round())
}

/// The pieces cut from the fabric opened out, in one layer: what of them is to be known.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OnOpen {
    /// Indices of the pieces, but for the waistbands laid across, which have their own words.
    pieces: Vec<u32>,
    /// One of them is cut twice, the second time mirrored.
    pair: bool,
    /// One of them is half of the piece: its paper is drawn round on both sides of its fold.
    halves: bool,
}

impl OnOpen {
    const NONE: Self = Self {
        pieces: Vec::new(),
        pair: false,
        halves: false,
    };

    /// Those of the layout of `pieces` last written into `laid`; the `rings` of a flounce as one, the
    /// first.
    fn of(laid: &FabricLayout, pieces: &[PrintPiece<'_>], rings: &Range<u32>) -> Self {
        let mut out = Self::NONE;
        for p in &laid.placed {
            let one = if rings.contains(&p.piece) {
                rings.start
            } else {
                p.piece
            };
            if p.folded || p.turn != Turn::None || out.pieces.contains(&one) {
                continue;
            }
            out.pieces.push(one);
            out.halves |= p.on_fold;
            let copies = pieces.get(p.piece as usize).map(copies_of);
            out.pair |= copies == Some(Copies::Pair);
        }
        out
    }

    /// How a piece that is not cut once lies on one layer: sentences with a space before.
    fn words(&self, lang: Lang) -> String {
        let mut out = String::new();
        if self.pair {
            out.push_str(match lang {
                Lang::En => {
                    " On a single layer, cut a pair one at a time: turn the paper face down for the \
                     second one."
                }
                Lang::It => {
                    " Nello strato solo, dei pezzi da tagliare 2 taglia prima uno e poi l'altro: per \
                     il secondo gira la carta a faccia in gi\u{F9}."
                }
            });
        }
        if self.halves {
            out.push_str(match lang {
                Lang::En => {
                    " On a single layer, draw round a piece \"on the fold\", then turn the paper over \
                     along its fold line and draw round the other half: cut the two halves as one \
                     piece."
                }
                Lang::It => {
                    " Nello strato solo, di un pezzo \u{AB}sulla piega\u{BB} disegna il contorno, poi \
                     ribalta la carta lungo la linea della piega e disegna l'altra met\u{E0}: le due \
                     met\u{E0} si tagliano insieme, in un pezzo intero."
                }
            });
        }
        out
    }
}

/// Every piece but a waistband laid across is cut on the fabric folded.
fn all_folded(need: &FabricNeed) -> bool {
    need.folded_mm >= need.length_mm || need.folded_mm > 0.0 && need.open_only_across
}

/// What is cut across the fabric with the waistbands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Across {
    Waistband,
    Cuffs,
    Both,
    /// The casing of an elastic.
    Casing,
}

fn waists(meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) -> Across {
    let sizes = band::of_sizes(meta, nest);
    let mut all = sizes.iter().flat_map(|(_, of)| &of.bands);
    let waist = all.clone().any(|b| b.cuff.is_none());
    // A garment has one waist, and one with an elastic has no sleeves.
    if sizes.iter().any(|(_, of)| of.has_casing()) {
        return Across::Casing;
    }
    match (all.any(|b| b.cuff.is_some()), waist) {
        (false, _) => Across::Waistband,
        (true, false) => Across::Cuffs,
        (true, true) => Across::Both,
    }
}

/// Where the waistband counted across the fabric is cut; empty if it lies along it, as the
/// other pieces do.
fn across_words(need: &FabricNeed, what: Across, lang: Lang) -> &'static str {
    if need.across && what == Across::Casing {
        return elastic::across_words(need.open_only_across, lang);
    }
    if need.across && what != Across::Waistband {
        return cuff::across_words(need.open_only_across, what == Across::Both, lang);
    }
    match (lang, need.across, need.open_only_across) {
        (_, false, _) => "",
        (Lang::En, true, true) => {
            " Cut the waistband after the other pieces: open the fabric out flat and lay the \
             waistband across it."
        }
        (Lang::En, true, false) => " Lay the waistband across the fabric.",
        (Lang::It, true, true) => {
            " Il cinturino taglialo dopo gli altri pezzi, di traverso, nella tela aperta."
        }
        (Lang::It, true, false) => " Il cinturino taglialo di traverso.",
    }
}

/// [`across_words`], `said`, of the `sizes` alone whose waistband lies across, the largest first.
fn across_at_sizes(said: &str, sizes: &[u32], lang: Lang) -> String {
    match lang {
        Lang::En => format!(" {}", zip::for_sizes(sizes, said.trim_start(), lang)),
        Lang::It => {
            let which = lang::pick(sizes.len(), "Taglia", "Taglie");
            let sizes: Vec<String> = sizes.iter().map(u32::to_string).collect();
            let own = said.replacen(" Il", " il", 1).replacen(" I ", " i ", 1);
            let own = own.replacen(" La ", " la ", 1);
            format!(" {which} {}:{own}", sizes.join(", "))
        }
    }
}

/// What the cover says of the fabric `need`; `None` if it cannot be said.
fn fabric_sentence(
    need: Result<FabricNeed, FabricError>,
    on_open: &OnOpen,
    names: &[String],
    across: Across,
    lang: Lang,
) -> Option<String> {
    match need {
        Ok(need) => Some(fabric_laid(&[(None, need)], on_open, names, across, lang)),
        Err(FabricError::TooWide(k)) => {
            let (name, width) = (piece_name(names, k), fabric_width_text());
            Some(match lang {
                Lang::En => {
                    format!("{name} does not fit on fabric {width} wide: you need a wider fabric.")
                }
                Lang::It => {
                    format!("{name} non sta nella tela alta {width}: serve una tela pi\u{F9} alta.")
                }
            })
        }
        Err(FabricError::NotFinite(_) | FabricError::BadWidth) => None,
    }
}

/// The fabric of a size (no size: the one of the print).
type SizeNeed = (Option<u32>, FabricNeed);

/// The fabric of sizes whose pieces are all laid in the same way ([`same_way`]), each with its
/// lengths if they differ (no size: the one of the print).
fn fabric_laid(
    each: &[SizeNeed],
    on_open: &OnOpen,
    names: &[String],
    across: Across,
    lang: Lang,
) -> String {
    let Some(&(_, need)) = each.first() else {
        return String::new();
    };
    let amounts = |of: &dyn Fn(&FabricNeed) -> f64| {
        let said = each
            .iter()
            .map(|(size, n)| (*size, lang::metres(of(n), lang)));
        amounts_text(said, lang)
    };
    let across = on_open.words(lang) + across_words(&need, across, lang);
    let head = fabric_head(amounts(&|n| n.length_mm), lang);
    if all_folded(&need) {
        return after_head(&head, folded_words(lang)) + &across;
    }
    if need.folded_mm <= 0.0 {
        return match lang {
            Lang::En => format!(
                "{head} Cut it opened out, in a single layer, and lay the pieces with the grainline \
                 along the length of the fabric.{across}"
            ),
            Lang::It => {
                let said = "si taglia aperta, in un solo strato, con il drittofilo nel senso della \
                            lunghezza.";
                after_head(&head, said) + &across
            }
        };
    }
    let open = on_open.pieces.iter().map(|&i| piece_name(names, i));
    let open = lang::list(&open.collect::<Vec<_>>(), lang);
    let (folded, one) = amounts(&|n| n.folded_mm);
    match lang {
        Lang::En => {
            let fold = if one {
                format!("Fold only the first {folded} in half lengthwise.")
            } else {
                format!("Fold only the first stretch in half lengthwise: {folded}.")
            };
            format!(
                "{head} {fold} Open out the rest and cut there, from a single layer: {open}. Lay all \
                 the pieces with the grainline along the length of the fabric.{across}"
            )
        }
        Lang::It => {
            let fold = if one {
                format!("piegala in due per il lungo per i primi {folded}.")
            } else {
                format!("piegala in due per il lungo solo nel primo tratto: {folded}.")
            };
            let head = after_head(&head, &fold);
            format!(
                "{head} Il resto lascialo aperto, e l\u{EC} taglia in un solo strato: {open}. \
                 Appoggia tutti i pezzi con il drittofilo nel senso della lunghezza.{across}"
            )
        }
    }
}

/// Whether two sizes lay their pieces in the same way: only the lengths may differ.
fn same_way((a, on_a): (&FabricNeed, &OnOpen), (b, on_b): (&FabricNeed, &OnOpen)) -> bool {
    let way = |n: &FabricNeed| {
        let folded = (all_folded(n), n.folded_mm > 0.0);
        (folded, n.across, n.open_only_across)
    };
    way(a) == way(b) && on_a == on_b
}

/// The fabric of a nested print (M5-T09): the length for every size in one sentence when each
/// is cut folded all along ("Ti serve 1,5 m per la 46, 1,4 m per la 44 e 1,4 m per la 42…"),
/// with the sizes whose waistband lies across; otherwise a sentence for the sizes that lay their
/// pieces in the same way.
fn nested_fabric_lines(
    c: &mut Canvas,
    meta: &PrintMeta<'_>,
    nest: &Nest<'_>,
    fly: bool,
    (names, rings): (&[String], Range<u32>),
    flow: &mut Flow,
    x: f64,
) {
    let lang = meta.lang;
    let what = waists(meta, Some(nest));
    let collars = collar::part_count(meta, Some(nest));
    let mut ws = FabricLayout::new();
    let (needs, opens): (Vec<_>, Vec<_>) = (nest.layers.iter())
        .zip(nest.edging)
        .map(|(l, edging)| {
            let extra = [collars, nest.strips.len()];
            let strips: Vec<Strip> = strips_to_cut(edging, fly).collect();
            let need = collar::fabric_need(l.pieces, extra, &strips, &mut ws);
            (need, OnOpen::of(&ws, l.pieces, &rings))
        })
        .unzip();
    let folded: Option<Vec<FabricNeed>> = needs
        .iter()
        .map(|n| n.ok().filter(|n| all_folded(n) && n.length_mm > 0.0))
        .collect();
    let said = if let Some(folded) = folded {
        if folded.is_empty() {
            return;
        }
        let long = folded.iter().map(|n| lang::metres(n.length_mm, lang));
        let long = nest.sizes.iter().map(|&size| Some(size)).zip(long);
        let turned = || folded.iter().zip(nest.sizes).filter(|(n, _)| n.across);
        let mut across = turned()
            .map(|(n, _)| across_words(n, what, lang))
            .max_by_key(|said| said.len())
            .unwrap_or_default()
            .to_owned();
        if !across.is_empty() && turned().count() < folded.len() {
            let sizes: Vec<u32> = turned().map(|(_, &size)| size).collect();
            across = across_at_sizes(&across, &sizes, lang);
        }
        let head = fabric_head(amounts_text(long, lang), lang);
        after_head(&head, folded_words(lang)) + &across
    } else {
        let Some(each) = fabric_by_sizes(&needs, &opens, nest.sizes, names, what, lang) else {
            return;
        };
        each
    };
    fabric_paragraph(c, &said, flow, x, lang);
}

/// What the cover says of the fabric of every size, once for those that say the same; `None` if
/// it cannot be said of any.
fn fabric_by_sizes(
    needs: &[Result<FabricNeed, FabricError>],
    opens: &[OnOpen],
    sizes: &[u32],
    names: &[String],
    across: Across,
    lang: Lang,
) -> Option<String> {
    // The sizes that lay their pieces in the same way, together.
    let mut ways: Vec<(Vec<SizeNeed>, &OnOpen)> = Vec::new();
    let mut out: Vec<(u32, String)> = Vec::new();
    for ((&need, open), &size) in needs.iter().zip(opens).zip(sizes) {
        let Ok(need) = need else {
            // A sentence that starts with the name of a piece keeps it as the user wrote it.
            if let Some(said) = fabric_sentence(need, open, names, across, lang) {
                out.push((size, zip::for_sizes(&[size], "", lang) + &said));
            }
            continue;
        };
        let same = ways.iter_mut();
        let mut same = same.filter(|(of, on)| same_way((&of[0].1, *on), (&need, open)));
        match same.next() {
            Some((of, _)) => of.push((Some(size), need)),
            None => ways.push((vec![(Some(size), need)], open)),
        }
    }
    for (of, open) in ways {
        let mut on: Vec<u32> = of.iter().filter_map(|(size, _)| *size).collect();
        on.sort_unstable();
        let said = fabric_laid(&of, open, names, across, lang);
        let long = |n: &FabricNeed| lang::metres(n.length_mm, lang);
        // With a length for each the sizes are said beside them.
        let said = if of.iter().all(|(_, n)| long(n) == long(&of[0].1)) {
            zip::for_sizes(&on, &said, lang)
        } else {
            said
        };
        out.push((on[0], said));
    }
    out.sort_by_key(|(size, _)| *size);
    let said: Vec<String> = out.into_iter().map(|(_, said)| said).collect();
    (!said.is_empty()).then(|| said.join(" "))
}

/// The letters of the seams `steps` sew, as read: "A", "A and B", "A, B and C"; with `pairs`,
/// each with itself: "A to A and B to B".
fn letters_text(steps: &[SeamStep], pairs: bool, lang: Lang) -> String {
    let all = steps.iter().flat_map(SeamStep::letters);
    let all = all.map(|l| match (lang, pairs) {
        (_, false) => l.to_string(),
        (Lang::En, true) => format!("{l} to {l}"),
        (Lang::It, true) => format!("{l} con {l}"),
    });
    lang::list(&all.collect::<Vec<_>>(), lang)
}

/// What the order of sewing says besides the seam table: whether there is a hem, and the
/// opening left to put the garment on (D116), of each size (`None`: the one size of the print),
/// from the largest.
struct Sewing<'a> {
    names: &'a [String],
    /// Which way the fold of each dart is pressed, by its letter.
    presses: Vec<(u32, Pressed)>,
    /// What the step of the hem says of the edges with an elastic.
    elastic: String,
    /// The line of the centre that goes under the crotch ([`SeamTable::crotch_line`]).
    crotch: Option<u32>,
    /// The seams to clip, by their letters, and the piece on which.
    clipped: Vec<(u32, u32)>,
    hems: Vec<(Option<u32>, bool)>,
    openings: &'a [(Option<u32>, &'a [Opening])],
    zips: &'a Chosen<'a>,
    /// The zip under a fly, and the steps that sew both.
    fly: Option<(u32, Vec<String>)>,
    slits: &'a Chosen<'a>,
    /// The steps that sew the waistbands on, after that of the zip found by itself, and their
    /// lines in the list of the seams.
    bands: Vec<String>,
    band_lines: Vec<(u32, String)>,
    /// What the pockets add round the step of their seam.
    pockets: Vec<pocket::Steps>,
    /// What makes the flounce and sews it on, on a border or in a seam.
    flounce: flounce::Steps,
    /// The hems with an elastic in them, after the others.
    elastic_hems: Vec<String>,
    /// The buttonholes and the buttons, after the hem.
    last: Vec<String>,
    /// The bands of each size, whose cuffs keep the end of a seam open.
    cuffs: Vec<(Option<u32>, &'a Bands)>,
    /// The letters of the seams that catch the end of a buttoned centre, which are sewn after all
    /// the others, and the steps of the facings, that come before them. Without such a seam those
    /// steps are in `bands`.
    caught: Vec<u32>,
    before_caught: Vec<String>,
}

/// Which way the fold of each dart of the garment is pressed: its cutting line is drawn for that.
fn dart_presses(pieces: &[PrintPiece<'_>], seams: &SeamTable) -> Vec<(u32, Pressed)> {
    let darts = seams.seams.iter().filter(|s| s.kind == SeamKind::Dart);
    let each = darts.filter_map(|s| {
        let caps = &pieces.get(s.sides[0].piece as usize)?.cut_line.darts;
        let own = |cap: &&DartCap| s.sides.iter().any(|side| cap.edges.contains(&side.edge));
        Some((s.label, caps.iter().find(own)?.pressed))
    });
    each.collect()
}

/// The steps of the centres that stay open, whose fastening nobody chose: without one the garment
/// does not close.
fn open_centre_steps(
    pieces: &[PrintPiece<'_>],
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) -> Vec<String> {
    let laps = lap::of_sizes(meta, nest);
    let open = |side: CentreSide| {
        pieces.iter().enumerate().any(|(i, piece)| {
            let mut centres = piece.centre.iter().enumerate();
            centres.any(|(e, c)| {
                c.is_some_and(|c| c.kind == CentreKind::Open && c.side == side)
                    && !laps.iter().any(|(_, of)| of.buttoned(i, e))
            })
        })
    };
    let sides = [CentreSide::Front, CentreSide::Back].into_iter();
    let say = |side| match meta.lang {
        Lang::En => {
            let centre = match side {
                CentreSide::Front => "centre front",
                CentreSide::Back => "centre back",
            };
            format!(
                "Finish the two open edges of the {centre}: fold the seam allowance to the wrong side \
                 along the dashed line, press and sew it down. To close them, sew on hooks and eyes, \
                 one every 3 cm, so that the two edges meet."
            )
        }
        Lang::It => {
            let centre = match side {
                CentreSide::Front => "centro davanti",
                CentreSide::Back => "centro dietro",
            };
            format!(
                "Rifinisci i due bordi aperti del {centre}: piega il margine verso il rovescio lungo \
                 la linea tratteggiata, stira e cucilo. Per chiuderli cuci dei gancetti, uno ogni \
                 3 cm, in modo che i due bordi si tocchino."
            )
        }
    };
    sides.filter(|&side| open(side)).map(say).collect()
}

/// The steps of the order of sewing, those of the seams `caught` last but for the hem, and the first
/// of these, with what waits for them ([`sew_last`]).
fn steps_in_order(
    seams: &SeamTable,
    hems: &[(Option<u32>, bool)],
    caught: &[u32],
    crotch: Option<u32>,
) -> (Vec<SeamStep>, Option<usize>) {
    let mut steps = Vec::new();
    sewing_order(seams, hems.iter().any(|(_, hem)| *hem), &mut steps);
    let catches = |s: &SeamStep| {
        let mut labels = s.seams.clone().filter_map(|n| seams.seams.get(n as usize));
        labels.any(|s| s.kind == SeamKind::Join && caught.contains(&s.label))
    };
    sew_last(seams, |label| caught.contains(&label), crotch, &mut steps);
    let first = steps.iter().position(catches);
    (steps, first)
}

/// The order of sewing (M5-T08), a paragraph for each step: "1. Sew darts A and B. …", "2. Sew
/// C to C.", … "4. Sew the hem. …", the darts of the garment in one step. Empty without steps.
fn sewing_text(table: &SeamTable, sewing: &mut Sewing<'_>, lang: Lang) -> Vec<String> {
    let some_hem = sewing.hems.iter().any(|(_, hem)| *hem);
    let (steps, first_caught) = steps_in_order(table, &sewing.hems, &sewing.caught, sewing.crotch);
    let mut said = Vec::new();
    let mut k = 0;
    let mut open = OpenCentres::new(sewing.openings);
    while k < steps.len() {
        let end = if steps[k].kind == StepKind::Dart {
            k + steps[k..]
                .iter()
                .take_while(|s| s.kind == StepKind::Dart)
                .count()
        } else {
            k + 1
        };
        let group = &steps[k..end];
        let done = k..end;
        if first_caught == Some(k) {
            said.extend_from_slice(&sewing.before_caught);
        }
        k = end;
        let count: usize = group.iter().map(|s| s.seams.len()).sum();
        let pairs = letters_text(group, true, lang);
        // A seam sewn whole.
        let plain = plain_step(group[0].kind, &pairs, lang);
        let seams = &group[0].seams;
        let zipped = zip::seam_step(sewing.zips, group[0].kind, seams, &pairs, &plain, lang);
        // Beside a zip the allowances are its strips: they are not cut.
        let pressed_open = zipped.is_none() && group[0].kind == StepKind::Seam && !group[0].round;
        let step = match group[0].kind {
            StepKind::Hem => hem_text(&sewing.hems, lang) + &sewing.elastic,
            _ if count == 0 => continue,
            StepKind::Seam | StepKind::Gathered | StepKind::Close if zipped.is_some() => {
                zipped.unwrap_or_default()
            }
            StepKind::Dart => {
                let letters = letters_text(group, false, lang);
                dart_step(count, &letters, lang) + &press_words(group, &sewing.presses, lang)
            }
            StepKind::Seam | StepKind::Gathered => plain,
            StepKind::Close => open.close_text(group, &plain, lang),
        };
        if group[0].kind == StepKind::Hem {
            said.extend_from_slice(&sewing.bands);
            said.extend(slit::steps(sewing.slits, lang));
            said.extend_from_slice(&sewing.flounce.border);
        }
        said.extend(sewing.flounce.before(seams));
        let step = step + &slit::seam_words(sewing.slits, seams, lang);
        let step = step + &cuff::seam_words(&sewing.cuffs, table, seams, lang);
        let caught = sewing.flounce.during(seams, lang);
        let of = (table, sewing.names);
        let tube = tube_words(of, &steps[..done.start], group, caught.is_none(), lang);
        let clip = (pressed_open && caught.is_none())
            .then(|| clip_words(&sewing.clipped, sewing.names, seams, lang));
        let closed = sewing.zips.is_empty();
        let meet = meet_words(table, &steps[..done.start], (group, closed), lang);
        let legs = leg_words(table, sewing.crotch, &steps[..done.start], group, lang);
        let step =
            step + &tube + meet + legs + &clip.unwrap_or_default() + &caught.unwrap_or_default();
        said.extend(pocket::round_step(
            &sewing.pockets,
            &steps,
            done.start,
            step,
            lang,
        ));
        said.extend(zip::zip_steps(
            sewing.zips,
            sewing.fly.as_ref(),
            &steps,
            done,
            lang,
        ));
    }
    if !some_hem {
        said.extend_from_slice(&sewing.bands);
        said.extend(slit::steps(sewing.slits, lang));
        said.extend_from_slice(&sewing.flounce.border);
    }
    said.extend_from_slice(&sewing.elastic_hems);
    said.extend_from_slice(&sewing.last);
    for (n, step) in (1..).zip(&mut said) {
        *step = format!("{n}. {step}");
    }
    said
}

/// The step that sews `pairs` ("A to A") whole.
fn plain_step(kind: StepKind, pairs: &str, lang: Lang) -> String {
    match (lang, kind) {
        (Lang::En, StepKind::Gathered) => format!("Sew {pairs}, gathering the longer side."),
        (Lang::En, StepKind::Close) => format!("Join the two halves: sew {pairs}."),
        (Lang::En, _) => format!("Sew {pairs}."),
        (Lang::It, StepKind::Gathered) => {
            format!("Cuci {pairs}, arricciando il lato pi\u{F9} lungo.")
        }
        (Lang::It, StepKind::Close) => format!("Unisci le due met\u{E0}: cuci {pairs}."),
        (Lang::It, _) => format!("Cuci {pairs}."),
    }
}

/// The step of the `count` darts `letters`: how a dart is sewn.
fn dart_step(count: usize, letters: &str, lang: Lang) -> String {
    match lang {
        Lang::En => {
            let (which, each) = lang::pick(count, ("dart", ""), ("darts", ", one at a time"));
            format!(
                "Sew {which} {letters}{each}. Do not cut a dart open: fold the fabric, right sides \
                 together, so that its two dashed lines lie one on the other, and sew along them from \
                 the edge to the point."
            )
        }
        Lang::It => {
            let (which, each) =
                lang::pick(count, ("la pince", ""), ("le pince", ", una alla volta"));
            format!(
                "Chiudi {which} {letters}{each}. La pince non si taglia: piega la stoffa, dritto contro \
                 dritto, in modo che le sue due linee tratteggiate combacino, e cuci su quelle linee \
                 dal bordo alla punta."
            )
        }
    }
}

/// Which way the folds of the darts `group` are pressed, with a space before; nothing if that is
/// not known.
fn press_words(group: &[SeamStep], presses: &[(u32, Pressed)], lang: Lang) -> String {
    let of = |way: Pressed| -> Vec<u32> {
        let all = group.iter().flat_map(|s| s.seams.clone());
        all.filter(|s| presses.contains(&(*s, way))).collect()
    };
    let (centre, down) = (of(Pressed::Centre), of(Pressed::Down));
    let one_way = match (lang, centre.is_empty(), down.is_empty()) {
        (_, true, true) => return String::new(),
        (Lang::En, false, true) => " Press the fold towards the centre of the garment.",
        (Lang::En, true, false) => " Press the fold downwards.",
        (Lang::It, false, true) => " Stira la piega verso il centro del capo.",
        (Lang::It, true, false) => " Stira la piega verso il basso.",
        (_, false, false) => {
            let [centre, down] = [centre, down].map(|of| zip::letters_of(&of, lang));
            return match lang {
                Lang::En => format!(
                    " Press the fold of {centre} towards the centre of the garment, and the fold of \
                     {down} downwards."
                ),
                Lang::It => format!(
                    " Stira la piega di {centre} verso il centro del capo, e quella di {down} verso il \
                     basso."
                ),
            };
        }
    };
    one_way.to_owned()
}

/// A sleeve that is set into a closed armhole ([`SeamStep::round`]).
struct Tube {
    /// Its pieces, all round.
    pieces: Vec<u32>,
    /// That of them the step sews.
    now: u32,
}

/// The sleeve that the step `group` sets in, a tube by then.
fn tube_of(seams: &SeamTable, group: &[SeamStep]) -> Option<Tube> {
    let step = group.iter().find(|s| s.round)?;
    let seam = seams.seams.get(step.seams.start as usize)?;
    let side = seams.sleeve_side(seam.curve)?;
    let along = seams
        .seams
        .iter()
        .filter(|s| s.kind == SeamKind::Join && s.curve == seam.curve);
    let mut pieces: Vec<u32> = along.map(|s| s.sides[side].piece).collect();
    pieces.sort_unstable();
    pieces.dedup();
    let now = seam.sides[side].piece;
    Some(Tube { pieces, now })
}

/// What the step `group` says after its own words of a gathered seam or of that of a sleeve, whose
/// allowances are not pressed open, and of pieces that are a tube by then: sentences with a space
/// before, or nothing. Without `press` only how it goes in: a flounce in the seam says where the
/// allowances go.
fn tube_words(
    (seams, names): (&SeamTable, &[String]),
    before: &[SeamStep],
    group: &[SeamStep],
    press: bool,
    lang: Lang,
) -> String {
    let tube = tube_of(seams, group);
    let gathered = group.iter().any(|s| s.kind == StepKind::Gathered);
    let mut out = String::new();
    if let Some(tube) = &tube {
        // Only the first of its seams says how it goes in.
        let again = |step: &SeamStep| {
            let of = tube_of(seams, std::slice::from_ref(step));
            of.is_some_and(|t| t.pieces == tube.pieces)
        };
        if !before.iter().any(again) {
            out = tube_in(&tube.pieces, names, lang);
        }
    }
    if !press || (tube.is_none() && !gathered) {
        return out;
    }
    let name = tube.map(|t| piece_name(names, t.now));
    let way = match (lang, name) {
        (_, None) => String::new(),
        (Lang::En, Some(name)) => {
            format!(" and turn them towards the \u{201C}{name}\u{201D} piece")
        }
        (Lang::It, Some(name)) => format!(" e girali verso il pezzo \u{AB}{name}\u{BB}"),
    };
    out + &match lang {
        Lang::En => {
            format!(" Do not press this seam open: zigzag the two seam allowances together{way}.")
        }
        Lang::It => format!(
            " Questa cucitura non si stira aperta: fai lo zigzag sui due margini insieme{way}."
        ),
    }
}

/// What the first step along a line that others end on says of them, with a space before: a waist,
/// between the sides of a bodice and those of a skirt. Nothing for a sleeve, which has its own words.
/// `closed`: no zip leaves one of them open.
fn meet_words(
    seams: &SeamTable,
    before: &[SeamStep],
    (group, closed): (&[SeamStep], bool),
    lang: Lang,
) -> &'static str {
    let curve = |s: &SeamStep| Some(seams.seams.get(s.seams.start as usize)?.curve);
    let own = group.first().filter(|s| {
        matches!(s.kind, StepKind::Seam | StepKind::Gathered) && !s.round && !s.seams.is_empty()
    });
    let Some(line) = own.and_then(curve) else {
        return "";
    };
    if !seams.is_crossed(line) || before.iter().any(|s| curve(s) == Some(line)) {
        return "";
    }
    match (lang, closed && seams.is_round(line)) {
        (Lang::En, false) => {
            " The seams that end at this edge on one side and on the other must meet: pin there first."
        }
        (Lang::It, false) => {
            " Le cuciture che arrivano a questo bordo da una parte e dall'altra devono combaciare: \
             metti l\u{EC} i primi spilli."
        }
        (Lang::En, true) => {
            " By now the two parts are closed all round: turn one of them right side out and slip it \
             into the other, which stays wrong side out, so that the right sides touch. The seams \
             that end at this edge must meet: pin there first."
        }
        (Lang::It, true) => {
            " Ormai le due parti sono chiuse tutt'intorno: girane una sul dritto e infilala \
             nell'altra, che resta sul rovescio, cos\u{EC} i due dritti si toccano. Le cuciture che \
             arrivano a questo bordo devono combaciare: metti l\u{EC} i primi spilli."
        }
    }
}

/// What a step that sews a stretch of the crotch says of the two legs, with a space before: the
/// first how, a later one only that they go one into the other again, if something came between.
fn leg_words(
    seams: &SeamTable,
    crotch: Option<u32>,
    before: &[SeamStep],
    group: &[SeamStep],
    lang: Lang,
) -> &'static str {
    let on = |s: &SeamStep| {
        let seam = seams.seams.get(s.seams.start as usize);
        s.kind == StepKind::Close && seam.is_some_and(|s| crotch == Some(s.curve))
    };
    if !group.iter().any(on) {
        return "";
    }
    match (lang, before.iter().any(on)) {
        (Lang::En, false) => {
            " By now each leg is a tube: turn one right side out and slip it into the other, so that \
             the right sides touch and the seams on the inside of the legs meet. Sew the curve \
             between the legs twice, one row on top of the other, because it takes the most strain, \
             and do not press it open."
        }
        (Lang::It, false) => {
            " Ormai ogni gamba \u{E8} un tubo: girane una sul dritto e infilala dentro l'altra, \
             cos\u{EC} i dritti si toccano e le cuciture all'interno delle gambe combaciano. Cuci due \
             volte la curva tra le gambe, una cucitura sopra l'altra, perch\u{E9} \u{E8} il punto che \
             tira di pi\u{F9}, e non stirarla aperta."
        }
        (Lang::En, true) => {
            " One leg goes inside the other, as before; start from the seam already sewn between the \
             legs, and sew the curve twice here too."
        }
        (Lang::It, true) => {
            " Una gamba va dentro l'altra, come prima; parti dalla cucitura gi\u{E0} fatta tra le \
             gambe, e cuci due volte la curva anche qui."
        }
    }
}

/// How the tube made of `pieces` goes into the garment, with a space before.
fn tube_in(pieces: &[u32], names: &[String], lang: Lang) -> String {
    let quoted = |&p: &u32| match lang {
        Lang::En => format!("\u{201C}{}\u{201D}", piece_name(names, p)),
        Lang::It => format!("\u{AB}{}\u{BB}", piece_name(names, p)),
    };
    let all: Vec<String> = pieces.iter().map(quoted).collect();
    let one = pieces.len() == 1;
    let of = lang::list(&all, lang);
    match lang {
        Lang::En => {
            let are = if one { "piece is" } else { "pieces are" };
            format!(
                " By now the {of} {are} a tube. Turn it right side out and slip it inside the \
                 garment, which stays wrong side out, so that the right sides touch."
            )
        }
        Lang::It => {
            let are = if one {
                format!("Il pezzo {of} ormai \u{E8}")
            } else {
                format!("I pezzi {of} ormai sono")
            };
            format!(
                " {are} un tubo: giralo sul dritto e infilalo dentro il capo, che resta sul rovescio, \
                 cos\u{EC} i due dritti si toccano."
            )
        }
    }
}

/// The step of the hem, with the sizes that have one if some have a waistband there.
fn hem_text(hems: &[(Option<u32>, bool)], lang: Lang) -> String {
    let said = match lang {
        Lang::En => {
            "Sew the hem. Fold the edge to the wrong side along the dashed line, tuck the cut edge \
             under, press, and sew close to the inner fold."
        }
        Lang::It => {
            "Fai l'orlo. Piega il bordo verso il rovescio lungo la linea tratteggiata, volta sotto il \
             bordo tagliato, stira e cuci vicino alla piega interna."
        }
    };
    if hems.iter().all(|(_, hem)| *hem) {
        return said.to_owned();
    }
    let with = hems.iter().filter(|(_, hem)| *hem);
    let mut sizes: Vec<u32> = with.filter_map(|(size, _)| *size).collect();
    sizes.sort_unstable();
    zip::for_sizes(&sizes, said, lang)
}

/// What is under the size of the test square on a sheet of A0.
const SQUARE_SAID: &str = "(100 mm \u{D7} 100 mm)";

/// The test square with its corner at `at`, marked in centimetres; `of`: what is under its size.
fn square(c: &mut Canvas, at: DVec2, of: &str) {
    let side = DVec2::splat(TEST_SQUARE_MM);
    c.stroke_gray(0.0);
    c.width_mm(CUT_MM);
    c.butt_caps();
    c.dash_mm(None);
    // The rectangle is written with its own `re`: the one operator in the page whose two
    // sides are exactly 100 mm.
    c.rect(at, at + side, "S");
    c.width_mm(0.2);
    for k in 1..10 {
        let t = f64::from(k) * TEST_SQUARE_MM / 10.0;
        let long = if k == 5 { 4.0 } else { 2.0 };
        c.line(at + DVec2::new(t, 0.0), at + DVec2::new(t, long));
        c.line(at + DVec2::new(0.0, t), at + DVec2::new(long, t));
    }
    c.fill_gray(0.0);
    c.text(
        Font::Bold,
        16.0,
        at + side / 2.0 - DVec2::new(0.0, 4.0),
        Align::Centre,
        0.0,
        "10 cm",
    );
    c.text(
        Font::Regular,
        9.0,
        at + side / 2.0 + DVec2::new(0.0, 4.0),
        Align::Centre,
        0.0,
        of,
    );
}

/// The map of the sheets in the box of corner `at` and size `size`: the sheets numbered as
/// they are printed, the blank ones crossed, the pieces small on them.
fn map(
    c: &mut Canvas,
    pieces: &[PrintPiece<'_>],
    sheet: &Sheet,
    at: DVec2,
    size: DVec2,
    lang: Lang,
) {
    let (title, crossed) = match lang {
        Lang::En => ("Sheet plan", "Crossed out: not needed, not printed."),
        Lang::It => (
            "Schema di montaggio",
            "Barrati: non servono, non si stampano.",
        ),
    };
    let step = sheet.paper.step_mm();
    let printable = sheet.paper.printable_mm();
    let (rows, cols) = (f64::from(sheet.rows.max(1)), f64::from(sheet.cols.max(1)));
    let full = printable + step * DVec2::new(cols - 1.0, rows - 1.0);
    let head = 6.0;
    let room = DVec2::new(size.x, size.y - head);
    let s = (room.x / full.x).min(room.y / full.y);
    let origin = at + DVec2::new(0.0, head);
    c.fill_gray(0.0);
    c.text(
        Font::Bold,
        10.0,
        at + DVec2::new(0.0, 3.0),
        Align::Left,
        0.0,
        title,
    );

    // The pieces, small, under the sheets.
    c.stroke_gray(0.5);
    c.width_mm(0.15);
    let mut scaled: Vec<DVec2> = Vec::new();
    for (i, (piece, &place)) in pieces.iter().zip(&sheet.at).enumerate() {
        let turn = sheet.turn.get(i).copied().unwrap_or_default();
        scaled.clear();
        scaled.extend(
            piece
                .cut_line
                .points
                .iter()
                .map(|&p| origin + (turn.apply(p) + place) * s),
        );
        c.polyline(&scaled, DVec2::ZERO, |_, _| true);
    }
    // The sheets.
    let n_size = (printable.y * s * 0.28).clamp(5.0, 11.0);
    for r in 0..sheet.rows {
        for col in 0..sheet.cols {
            let corner = origin + DVec2::new(f64::from(col), f64::from(r)) * step * s;
            let end = corner + printable * s;
            let printed = sheet.pages.iter().position(|p| p.row == r && p.col == col);
            let centre = (corner + end) / 2.0;
            if let Some(index) = printed {
                c.stroke_gray(0.0);
                c.width_mm(0.25);
                c.dash_mm(None);
                c.rect(corner, end, "S");
                c.fill_gray(0.0);
                c.text(
                    Font::Bold,
                    n_size,
                    centre - DVec2::new(0.0, n_size * 0.18),
                    Align::Centre,
                    0.0,
                    &(index + 1).to_string(),
                );
                let label = sheet_label(&sheet.pages[index]);
                c.fill_gray(0.35);
                c.text(
                    Font::Regular,
                    (n_size * 0.55).max(4.5),
                    centre + DVec2::new(0.0, n_size * 0.3),
                    Align::Centre,
                    0.0,
                    &label,
                );
            } else {
                c.stroke_gray(0.6);
                c.width_mm(0.15);
                c.dash_mm(Some([1.0, 1.0]));
                c.rect(corner, end, "S");
                c.dash_mm(None);
                c.line(corner, end);
                c.line(DVec2::new(corner.x, end.y), DVec2::new(end.x, corner.y));
            }
        }
    }
    if sheet.pages.len() as u64 == u64::from(sheet.rows) * u64::from(sheet.cols) {
        return;
    }
    c.stroke_gray(0.0);
    c.fill_gray(0.0);
    c.text(
        Font::Regular,
        7.5,
        origin + DVec2::new(0.0, full.y * s + 4.0),
        Align::Left,
        0.0,
        crossed,
    );
}

#[allow(clippy::too_many_lines)]
fn piece_list(
    c: &mut Canvas,
    (pieces, meta, nest): (&[PrintPiece<'_>], &PrintMeta<'_>, Option<&Nest<'_>>),
    names: &[String],
    flow: &mut Flow,
    x: f64,
    width_mm: f64,
    lang: Lang,
) {
    let title = match lang {
        Lang::En => "Pattern pieces",
        Lang::It => "Pezzi",
    };
    flow.title(c, x, title);
    // The lines are 3 mm further in than the title.
    let inner_pt = (width_mm - 3.0) * PT_PER_MM;
    let strips = band::strip_count(meta.bands, nest);
    let after = facing::after_parts(meta, nest);
    for (i, (piece, name)) in pieces.iter().zip(names).enumerate() {
        let copies = if i + strips >= pieces.len() {
            band::copies_at(meta, nest, i, pieces.len()).to_owned()
        } else if collar::part_of(meta, nest, i, pieces.len()).is_some() {
            collar::copies(lang).join(" ")
        } else {
            copies_text(piece, lang).to_owned()
        };
        let mut line = format!("{name}: {}", copies.to_lowercase());
        if facing::part_index(meta.facings, i, pieces.len(), after).is_some()
            || lap::part_of(meta, nest, i, pieces.len()).is_some()
            || matches!(
                fly::part_of(meta, nest, i, pieces.len()),
                Some((_, fly::Part::Facing))
            )
        {
            line.push(' ');
            line.push_str(facing::interfacing_text(piece, lang));
        }
        for part in text::wrap(Font::Regular, 9.0, inner_pt, &line) {
            if !flow.line(c, Font::Regular, 9.0, x + 3.0, &part) {
                return;
            }
        }
    }
    // What the centre of a piece means for whoever cuts and sews (M3-T18).
    let mut notes = Vec::new();
    if pieces.iter().any(|p| has_centre(p, CentreKind::Fold)) {
        let said = match lang {
            Lang::En => {
                "Piece on the fold: fold the fabric in two and lay the fold line of the piece \
                 (dashes and dots) on the fold of the fabric. Cut through both layers: opened out, \
                 it is the whole piece."
            }
            Lang::It => {
                "Pezzo sulla piega: piega il tessuto in doppio e appoggia la linea della piega \
                 (tratto e punto) sulla piega: tagliando ottieni il pezzo intero."
            }
        };
        notes.push(said.to_owned());
    }
    // Those of the flies and the waistbands have their own words.
    let once = pieces.iter().enumerate().any(|(i, piece)| {
        copies_of(piece) == Copies::One
            && !piece.piece.is_empty()
            && i + strips < pieces.len()
            && fly::part_of(meta, nest, i, pieces.len()).is_none()
    });
    if once {
        notes.push(cut_once_note(lang).to_owned());
    }
    let laps = lap::of_sizes(meta, nest);
    for (i, (piece, name)) in pieces.iter().zip(names).enumerate() {
        for (e, centre) in piece.centre.iter().enumerate() {
            let Some(centre) = centre else { continue };
            // The section on the buttons says how a buttoned one closes.
            let buttoned = laps.iter().any(|(_, of)| of.buttoned(i, e));
            if centre.kind == CentreKind::Open && !buttoned {
                let hooks = hooks_mm(pieces, nest, i, e);
                notes.push(open_centre_note(name, centre.side, hooks, lang));
            }
        }
    }
    // The free edges that are gathered (M3-T26b): no seam lists them. Nested, the length it
    // is gathered to is that of each size (M1 of the review of M5): one for each.
    for (i, (piece, name)) in pieces.iter().zip(names).enumerate() {
        for (edge, g) in piece.gather.iter().enumerate() {
            let Some(g) = g else {
                continue;
            };
            let said = match nest {
                None => gather_text(g.ease, g.from_mm, g.to_mm, lang),
                Some(nest) => nest
                    .layers
                    .iter()
                    .zip(nest.sizes)
                    .filter_map(|(layer, size)| {
                        let g = layer.pieces.get(i)?.gather.get(edge).copied().flatten()?;
                        let said = gather_text(g.ease, g.from_mm, g.to_mm, lang);
                        Some(match lang {
                            Lang::En => format!("size IT {size}, {said}"),
                            Lang::It => format!("taglia {size} {said}"),
                        })
                    })
                    .collect::<Vec<_>>()
                    .join("; "),
            };
            if !has_elastic(pieces, meta, i, edge) {
                // What finishes it keeps it at that length.
                notes.push(match lang {
                    Lang::En => format!(
                        "{name}, free edge drawn as a wavy line: {said}. Spread the extra fabric \
                         evenly."
                    ),
                    Lang::It => format!(
                        "{name}: bordo libero ondulato, {said}: distribuisci l'arricciatura in modo \
                         uniforme."
                    ),
                });
                continue;
            }
            let elastic = elastic_mm(pieces, nest, i, edge);
            let elastic = lang::cm((elastic / 50.0 - 1e-6).ceil() * 50.0, lang);
            notes.push(match lang {
                Lang::En => format!(
                    "{name}, free edge drawn as a wavy line: {said}. An elastic in the hem gathers \
                     it: you need about {elastic} of elastic 5 mm wide."
                ),
                Lang::It => format!(
                    "{name}: bordo libero ondulato, {said}. Lo arriccia un elastico nell'orlo: ti \
                     servono circa {elastic} di elastico largo 5 mm."
                ),
            });
        }
    }
    for note in notes {
        for part in text::wrap(Font::Regular, 9.0, inner_pt, &note) {
            if !flow.line(c, Font::Regular, 9.0, x + 3.0, &part) {
                return;
            }
        }
    }
}

/// The note of the list of the pieces on those cut once that are on no fold.
const fn cut_once_note(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "\"Cut 1\" without \"on the fold\": cut it from a single layer of fabric, with the right \
             side of the fabric facing up and the printed side of the paper facing up. From folded \
             fabric you would get two; with the paper face down you would get its mirror image."
        }
        Lang::It => {
            "\u{AB}Tagliare 1\u{BB} senza \u{AB}sulla piega\u{BB}: taglia in un solo strato, con il \
             dritto del tessuto in alto e le scritte della carta in alto. Dal tessuto piegato \
             verrebbero due pezzi; con la carta a faccia in gi\u{F9} il pezzo verrebbe al contrario, \
             come in uno specchio."
        }
    }
}

/// What of an elastic goes over its other end, mm.
const ELASTIC_LAP_MM: f64 = 20.0;

/// The elastic for the gathered edge `edge` of piece `i`, for all its copies, at the size that
/// takes the most, mm.
fn elastic_mm(pieces: &[PrintPiece<'_>], nest: Option<&Nest<'_>>, i: usize, edge: usize) -> f64 {
    let of = |pieces: &[PrintPiece<'_>]| {
        let piece = pieces.get(i)?;
        let to_mm = piece.gather.get(edge).copied().flatten()?.to_mm;
        Some(match copies_of(piece) {
            Copies::Pair => 2.0 * (to_mm + ELASTIC_LAP_MM),
            // The gather is that of the half.
            Copies::OnFold => 2.0 * to_mm + ELASTIC_LAP_MM,
            Copies::One => to_mm + ELASTIC_LAP_MM,
        })
    };
    let layers = nest.map(|n| n.layers.iter().filter_map(|l| of(l.pieces)));
    layers.map_or_else(|| of(pieces).unwrap_or(0.0), |all| all.fold(0.0, f64::max))
}

/// Whether an elastic in the hem gathers edge `edge` of piece `i`: a free edge at the bottom that no
/// band holds.
fn has_elastic(pieces: &[PrintPiece<'_>], meta: &PrintMeta<'_>, i: usize, edge: usize) -> bool {
    let banded = meta.bands.bands.iter().flat_map(|b| &b.edges);
    let mut banded = banded.into_iter();
    let gathered = pieces[i].gather.get(edge).copied().flatten().is_some();
    gathered
        && faces_down(pieces[i].piece, edge)
        && !banded.any(|&(p, e)| (p as usize, e as usize) == (i, edge))
}

/// [`elastic_words`] of the garment.
fn elastic_step(
    pieces: &[PrintPiece<'_>],
    names: &[String],
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) -> String {
    let mut on = Vec::new();
    let mut long = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        for (edge, g) in piece.gather.iter().enumerate() {
            let Some(g) = g.filter(|_| has_elastic(pieces, meta, i, edge)) else {
                continue;
            };
            let name = piece_name(names, i.try_into().unwrap_or(u32::MAX));
            on.push(match meta.lang {
                Lang::En => format!("\u{201C}{name}\u{201D}"),
                Lang::It => format!("\u{AB}{name}\u{BB}"),
            });
            let whole = if copies_of(piece) == Copies::OnFold {
                2.0
            } else {
                1.0
            };
            long.push(whole * g.to_mm + ELASTIC_LAP_MM);
        }
    }
    let one = match long[..] {
        [mm] if nest.is_none() => Some(mm),
        _ => None,
    };
    elastic_words(&on, one, meta.lang)
}

/// What the step of the hem says of the edges that an elastic gathers, `on` these pieces, with a
/// space before; `one`: its length at the one size of the print.
fn elastic_words(on: &[String], one: Option<f64>, lang: Lang) -> String {
    if on.is_empty() {
        return String::new();
    }
    let of = lang::list(on, lang);
    let cut = one.map(|mm| lang::cm((mm / 5.0).round() * 5.0, lang));
    let lap = lang::cm(ELASTIC_LAP_MM, lang);
    match lang {
        Lang::En => {
            let cut = cut.map_or_else(
                || "to the length the edge is gathered to for your size, plus 2 cm".to_owned(),
                |cut| format!("{cut} long"),
            );
            format!(
                " Leave 2 cm of the hem of {of} unsewn. For each of these edges cut the elastic \
                 {cut}, and pass it through the hem with a safety pin. Lay its ends one over the \
                 other by {lap}, sew them together and close the gap."
            )
        }
        Lang::It => {
            let cut = cut.map_or_else(
                || "lungo quanto il bordo arricciato della tua taglia pi\u{F9} 2 cm".to_owned(),
                |cut| format!("lungo {cut}"),
            );
            format!(
                " Lascia aperti 2 cm dell'orlo di {of}. Per ognuno di questi bordi taglia l'elastico \
                 {cut} e fallo passare nell'orlo con una spilla da balia. Sovrapponi le due \
                 estremit\u{E0} di {lap}, cucile insieme e chiudi l'apertura."
            )
        }
    }
}

/// From one hook and eye to the next, mm.
const HOOKS_APART_MM: f64 = 30.0;

/// How long edge `edge` of piece `i` is, at the size that has it longest, mm.
fn hooks_mm(pieces: &[PrintPiece<'_>], nest: Option<&Nest<'_>>, i: usize, edge: usize) -> f64 {
    let of = |pieces: &[PrintPiece<'_>]| {
        let edge = pieces.get(i).and_then(|p| p.piece.edges.get(edge));
        edge.map_or(0.0, |e| e.len_mm)
    };
    match nest {
        Some(nest) => (nest.layers.iter()).fold(0.0, |most, l| f64::max(most, of(l.pieces))),
        None => of(pieces),
    }
}

/// The note of the list of the pieces on a centre that is not sewn, whose fastening nobody chose.
fn open_centre_note(name: &str, side: CentreSide, long_mm: f64, lang: Lang) -> String {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let hooks = (long_mm / HOOKS_APART_MM).floor() as u32 + 1;
    match lang {
        Lang::En => {
            let side = match side {
                CentreSide::Front => "front",
                CentreSide::Back => "back",
            };
            format!(
                "{name}: do not sew the centre {side}. It stays open so that you can put the \
                 garment on. To close it you need {hooks} hooks and eyes."
            )
        }
        Lang::It => {
            let side = match side {
                CentreSide::Front => "davanti",
                CentreSide::Back => "dietro",
            };
            format!(
                "{name}: il centro {side} resta aperto, non si cuce (per indossare). Per chiuderlo \
                 ti servono {hooks} gancetti."
            )
        }
    }
}

fn piece_name(names: &[String], index: u32) -> &str {
    names.get(index as usize).map_or("?", String::as_str)
}

/// The line of the legend of the wavy edge, only if the garment has one.
fn gather_note(c: &mut Canvas, seams: &SeamTable, flow: &mut Flow, x: f64, lang: Lang) {
    if seams.seams.iter().any(|s| s.gather().is_some()) {
        let said = match lang {
            Lang::En => {
                "Wavy edge: it is longer than the edge it is sewn to, on purpose. Gather it before you \
                 pin: sew two rows of long stitches near the cut edge, then pull their threads until \
                 it is as long as the other edge, and spread the extra fabric evenly between the \
                 notches. If the difference is small, pins close together are enough: this is called \
                 easing in."
            }
            Lang::It => {
                "Bordo ondulato: pi\u{F9} lungo dell'altro di proposito. Arriccialo prima di mettere \
                 gli spilli: fai due file di punti lunghi vicino al bordo tagliato, poi tira i fili \
                 finch\u{E9} \u{E8} lungo come l'altro, e distribuisci l'arricciatura in modo uniforme tra \
                 le tacche. Se la differenza \u{E8} poca bastano gli spilli, uno vicino all'altro: si \
                 dice molleggiare."
            }
        };
        for part in text::wrap(Font::Regular, 9.0, COVER_WIDTH_MM * PT_PER_MM, said) {
            flow.line(c, Font::Regular, 9.0, x, &part);
        }
    }
}

/// The title of the seams; `of`: the size their lengths are of.
fn seams_title(of: Option<u32>, lang: Lang) -> String {
    match (lang, of) {
        (Lang::En, Some(size)) => format!("Seams (lengths for size IT {size})"),
        (Lang::En, None) => "Seams".to_owned(),
        (Lang::It, Some(size)) => format!("Cuciture (lunghezze della taglia {size})"),
        (Lang::It, None) => "Cuciture".to_owned(),
    }
}

/// A seam allowance narrower than this is not snipped for the notches, mm: 3 mm of cut would come
/// too close to the seam.
const SNIP_ROOM_MM: f64 = 6.0;

/// The narrowest and the widest allowance of the edges that are sewn together, to half a
/// millimetre, as drawn: from the seam line to the cutting line. `None` without any.
fn sewn_allowances(pieces: &[PrintPiece<'_>], seams: &SeamTable) -> Option<[f64; 2]> {
    let joins = seams.seams.iter().filter(|s| s.kind == SeamKind::Join);
    let all = joins.flat_map(|s| {
        s.sides
            .iter()
            .filter_map(|side| sewn_allowance(pieces, side))
    });
    all.fold(None, |found: Option<[f64; 2]>, mm| {
        Some(found.map_or([mm; 2], |[low, high]| [low.min(mm), high.max(mm)]))
    })
}

/// The allowance beside one side of a seam, mm, to the half millimetre.
fn sewn_allowance(pieces: &[PrintPiece<'_>], side: &SeamSide) -> Option<f64> {
    let piece = pieces.get(side.piece as usize)?;
    let edge = piece.piece.edges.get(side.edge as usize)?;
    let line = (piece.piece.points).get(edge.line.start as usize..edge.line.end as usize)?;
    let cut = &piece.cut_line.points;
    let to_cut = |p: DVec2| {
        let near = cut.windows(2).map(|w| {
            let along = w[1] - w[0];
            let t = (p - w[0]).dot(along) / along.length_squared().max(f64::MIN_POSITIVE);
            p.distance(w[0] + along * t.clamp(0.0, 1.0))
        });
        near.fold(f64::INFINITY, f64::min)
    };
    // Away from the corners, where the allowance of the next edge can be nearer.
    let whole: f64 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut all = [0.35, 0.5, 0.65].map(|share| {
        let mut left = share * whole;
        for w in line.windows(2) {
            let len = w[0].distance(w[1]);
            if len > 0.0 && left <= len {
                return to_cut(w[0].lerp(w[1], left / len));
            }
            left -= len;
        }
        f64::INFINITY
    });
    all.sort_by(f64::total_cmp);
    all[1].is_finite().then(|| (all[1] * 2.0).round() / 2.0)
}

/// How much shorter than its seam the cut edge of an allowance may be along [`CLIP_ALONG_MM`] and
/// still lie flat when the seam is pressed open, mm: beyond it the fabric would have to stretch by more
/// than 6%. The elbow of a two-piece sleeve asks for 6.4 to 9.5 at the nine sizes; at 44 no other seam
/// of the reference garments asks for more than 5.5, and at 38 and 54 a few reach 6.5.
const CLIP_SHORT_MM: f64 = 6.0;
/// The stretch of the seam it is measured along, mm.
const CLIP_ALONG_MM: f64 = 100.0;

/// How much shorter than its seam the cut edge beside `side` is where the edge hollows most, along
/// [`CLIP_ALONG_MM`], mm: the allowance times the angle the edge turns by there.
fn short_mm(pieces: &[PrintPiece<'_>], side: &SeamSide) -> f64 {
    let Some(allowance) = sewn_allowance(pieces, side) else {
        return 0.0;
    };
    let line = pieces[side.piece as usize]
        .piece
        .edge_points(side.edge as usize);
    let mut at = 0.0;
    let turns: Vec<(f64, f64)> = (line.windows(3))
        .map(|w| {
            let (a, b) = (w[1] - w[0], w[2] - w[1]);
            at += a.length();
            // The outline goes round the piece on its right: to the left it hollows.
            (at, a.angle_to(b))
        })
        .collect();
    let mut most = 0.0_f64;
    for (k, from) in turns.iter().enumerate() {
        let mut turned = 0.0;
        for (_, by) in turns[k..]
            .iter()
            .take_while(|t| t.0 <= from.0 + CLIP_ALONG_MM)
        {
            turned += by;
            most = most.max(turned);
        }
    }
    most * allowance
}

/// The seams whose allowance has to be clipped on a side to be pressed open, each with the piece it
/// is on, at some size of `layers`. Not one of the centre: the allowances of a crotch stand, and
/// cuts weaken it.
fn clipped(layers: &[&[PrintPiece<'_>]], seams: &SeamTable) -> Vec<(u32, u32)> {
    let joins = seams
        .seams
        .iter()
        .filter(|s| s.kind == SeamKind::Join && !s.sides[1].twin);
    let sides = joins.flat_map(|s| s.sides.iter().map(|side| (s.label, side)));
    let short = |side: &SeamSide| layers.iter().any(|of| short_mm(of, side) > CLIP_SHORT_MM);
    let on = sides.filter(|(_, side)| short(side));
    on.map(|(label, side)| (label, side.piece)).collect()
}

/// What the step that sews `run` says of the allowances to clip, with a space before; or nothing.
fn clip_words(clipped: &[(u32, u32)], names: &[String], run: &Range<u32>, lang: Lang) -> String {
    let mut on: Vec<u32> = (clipped.iter())
        .filter(|(seam, _)| run.contains(seam))
        .map(|(_, piece)| *piece)
        .collect();
    on.sort_unstable();
    on.dedup();
    if on.is_empty() {
        return String::new();
    }
    let quoted = |&p: &u32| match lang {
        Lang::En => format!("\u{201C}{}\u{201D}", piece_name(names, p)),
        Lang::It => format!("\u{AB}{}\u{BB}", piece_name(names, p)),
    };
    let all: Vec<String> = on.iter().map(quoted).collect();
    let of = lang::list(&all, lang);
    match lang {
        Lang::En => format!(
            " Where the seam is most curved, clip the seam allowance of {of}: make small cuts every \
             1-2 cm, without reaching the seam. It then lies flat when you press the seam open."
        ),
        Lang::It => format!(
            " Dove la cucitura \u{E8} pi\u{F9} curva, intacca il margine di {of}: fai dei taglietti ogni \
             1-2 cm, senza arrivare alla cucitura. Cos\u{EC} resta piatto quando la stiri aperta."
        ),
    }
}

/// What to carry from the paper to the fabric while one lies on the other: afterwards the seam line,
/// the darts and the notches are only on the paper.
fn marks_text(allowances: Option<[f64; 2]>, lang: Lang) -> String {
    let snip = allowances.is_some_and(|[low, _]| low >= SNIP_ROOM_MM);
    match lang {
        Lang::En => {
            let notches = if snip {
                "snip 3 mm into the edge at each notch, and mark"
            } else {
                "mark each notch with tailor's chalk: do not cut into the edge, the seam is too close. \
                 Mark"
            };
            format!(
                "Before you lift the paper off the fabric, {notches} the dart lines, circles and \
                 crosses on the wrong side with tailor's chalk."
            )
        }
        Lang::It => {
            let notches = if snip {
                "fai un taglietto di 3 mm nel bordo a ogni tacca, e segna"
            } else {
                "segna ogni tacca con il gesso da sarta: non tagliare il bordo, la cucitura \u{E8} \
                 troppo vicina. Segna"
            };
            format!(
                "Prima di togliere la carta dal tessuto, {notches} sul rovescio, con il gesso da \
                 sarta, le linee delle pince, i cerchietti e le croci."
            )
        }
    }
}

/// Where to sew: the dashed line is on the paper, the machine follows the edge of the fabric.
fn distance_text(allowances: Option<[f64; 2]>, lang: Lang) -> String {
    let Some([low, high]) = allowances else {
        return String::new();
    };
    let cm = |mm| lang::cm(mm, lang);
    match lang {
        Lang::En if high <= 0.0 => {
            " This pattern has no seam allowances: cut the fabric 1 cm outside \
                                    the line, and sew 1 cm from the edge."
                .to_owned()
        }
        Lang::En if high > low => format!(
            " The dashed line is the seam line. Its distance from the cut edge is not the same \
             everywhere, from {} to {}: measure it on the pattern before each seam, and sew at that \
             distance from the edge.",
            cm(low),
            cm(high)
        ),
        Lang::En => format!(
            " The dashed line is the seam line, {} inside the cut edge: sew at that distance from the \
             edge.",
            cm(low)
        ),
        Lang::It if high <= 0.0 => {
            " Questo cartamodello non ha margini: taglia il tessuto 1 cm fuori \
                                    dalla linea, e cuci a 1 cm dal bordo."
                .to_owned()
        }
        Lang::It if high > low => format!(
            " La linea tratteggiata \u{E8} la linea di cucitura. La sua distanza dal bordo tagliato \
             non \u{E8} uguale dappertutto, va da {} a {}: misurala sul cartamodello prima di ogni \
             cucitura, e cuci a quella distanza dal bordo.",
            cm(low),
            cm(high)
        ),
        Lang::It => format!(
            " La linea tratteggiata \u{E8} la linea di cucitura, {} all'interno del bordo tagliato: \
             cuci a quella distanza dal bordo.",
            cm(low)
        ),
    }
}

/// How a seam is sewn, said once: the steps say only what is different.
fn every_seam(allowances: Option<[f64; 2]>, lang: Lang) -> String {
    let distance = distance_text(allowances, lang);
    match lang {
        Lang::En => format!(
            "How every seam is sewn, unless a step says otherwise. Lay the two edges one on the \
             other, right sides together (the right side is the one that shows when you wear the \
             garment). Use thread of the colour of the fabric and stitches 2.5 mm long, and try them \
             first on a scrap with two layers. Match the notches, the short lines across the \
             edges, and pin.{distance} Sew a few stitches backwards at each end. Take out the pins. Zigzag the two cut edges, so that \
             they do not fray. Then press the seam allowances open: they are the strips between the \
             seam and the cut edges."
        ),
        Lang::It => format!(
            "Come si fa ogni cucitura, se il passo non dice altro. Metti i due bordi uno sull'altro, \
             dritto contro dritto (il dritto \u{E8} il lato che si vede quando indossi il capo). Usa \
             filo del colore della stoffa e punti lunghi 2,5 mm, e provali prima su un ritaglio in \
             due strati. Fai combaciare le tacche, i trattini sui bordi, e metti gli spilli.{distance} All'inizio e \
             alla fine fai qualche punto indietro. Togli gli spilli. Fai lo zigzag sui due bordi \
             tagliati, perch\u{E9} non si sfilaccino. Poi stira aperti i margini, cio\u{E8} le strisce \
             tra la cucitura e i bordi tagliati."
        ),
    }
}

/// The seams of the cover; `of`: the size their lengths are of, in a nested print.
#[allow(clippy::too_many_arguments)]
fn seam_list(
    c: &mut Canvas,
    pieces: &[PrintPiece<'_>],
    names: &[String],
    seams: &SeamTable,
    sewing: &mut Sewing<'_>,
    flow: &mut Flow,
    x: f64,
    of: Option<u32>,
    lang: Lang,
) {
    let order = sewing_text(seams, sewing, lang);
    if seams.seams.is_empty() && order.is_empty() {
        return;
    }
    flow.title(c, x, &seams_title(of, lang));
    if order.is_empty() {
        let said = match lang {
            Lang::En => {
                "Sew together the edges with the same letter, notch to notch. Start with the darts."
            }
            Lang::It => {
                "Cuci i bordi con la stessa lettera, tacca contro tacca; comincia dalle pince."
            }
        };
        flow.line(c, Font::Regular, 9.0, x, said);
    } else {
        if seams.seams.iter().any(|s| s.kind == SeamKind::Join) {
            let allowances = sewn_allowances(pieces, seams);
            for said in [marks_text(allowances, lang), every_seam(allowances, lang)] {
                for part in text::wrap(Font::Regular, 9.0, COVER_WIDTH_MM * PT_PER_MM, &said) {
                    flow.line(c, Font::Regular, 9.0, x, &part);
                }
            }
        }
        let head = match lang {
            Lang::En => {
                "Sew together the edges with the same letter, notch to notch, in this order:"
            }
            Lang::It => "Cuci i bordi con la stessa lettera, tacca contro tacca, in quest'ordine:",
        };
        for said in std::iter::once(head).chain(order.iter().map(String::as_str)) {
            for part in text::wrap(Font::Regular, 9.0, COVER_WIDTH_MM * PT_PER_MM, said) {
                flow.line(c, Font::Regular, 9.0, x, &part);
            }
        }
    }
    if seams.seams.is_empty() {
        return;
    }
    // A seam of a piece cut on the fold is on both halves of the garment.
    let on_fold = |piece: u32| {
        pieces
            .get(piece as usize)
            .is_some_and(|p| has_centre(p, CentreKind::Fold))
    };
    let twice = |seam: &mou_pattern::seams::Seam| {
        seam.kind == SeamKind::Join
            && !seam.sides[1].twin
            && (on_fold(seam.sides[0].piece) || on_fold(seam.sides[1].piece))
    };
    if seams.seams.iter().any(twice) {
        let said = match lang {
            Lang::En => {
                "\u{D7}2: there are two of this seam, one on each half of the garment, because the \
                 piece cut on the fold is whole."
            }
            Lang::It => {
                "\u{D7}2: la cucitura c'\u{E8} su tutte e due le met\u{E0}, perch\u{E9} il pezzo \
                 sulla piega \u{E8} intero."
            }
        };
        flow.line(c, Font::Regular, 9.0, x, said);
    }
    gather_note(c, seams, flow, x, lang);
    let mut lines: Vec<(u32, String)> = seams
        .seams
        .iter()
        .map(|seam| (seam.label, seam_text(seam, names, twice(seam), lang)))
        .collect();
    lines.extend_from_slice(&sewing.band_lines);
    seam_columns(c, &lines, flow, x);
}

/// The line of `seam` in the list of the cover: what it joins and the length of its sides;
/// `twice` if it is on both halves of the garment.
fn seam_text(seam: &mou_pattern::seams::Seam, names: &[String], twice: bool, lang: Lang) -> String {
    let (a, b) = (
        piece_name(names, seam.sides[0].piece),
        piece_name(names, seam.sides[1].piece),
    );
    let what = match (lang, seam.kind) {
        (Lang::En, SeamKind::Join) if seam.sides[1].twin => format!("{a} with its mirrored copy"),
        (Lang::En, SeamKind::Join) if twice => format!("{a} with {b} \u{D7}2"),
        (Lang::En, SeamKind::Join) => format!("{a} with {b}"),
        (Lang::En, SeamKind::Dart) => format!("{a}, dart"),
        (Lang::It, SeamKind::Join) if seam.sides[1].twin => {
            format!("{a} con la sua copia in specchio")
        }
        (Lang::It, SeamKind::Join) if twice => format!("{a} con {b} \u{D7}2"),
        (Lang::It, SeamKind::Join) => format!("{a} con {b}"),
        (Lang::It, SeamKind::Dart) => format!("pince di {a}"),
    };
    let both = || {
        let [one, other] = seam.len_mm.map(|mm| lang::mm(mm, lang));
        match lang {
            Lang::En => format!("{one} and {other} mm"),
            Lang::It => format!("{one} e {other} mm"),
        }
    };
    let said = || {
        seam.gather()
            .map_or_else(both, |g| seam_gather_text(&g, lang))
    };
    let lengths = match seam.fit() {
        SeamFit::Matched => said(),
        SeamFit::Off { mm } => {
            let (said, off) = (said(), lang::mm(mm.abs(), lang));
            let most = lang::mm(SEAM_TOL_MM, lang);
            match lang {
                Lang::En => format!("{said}, difference {off} mm (more than {most})"),
                Lang::It => format!("{said}, differenza {off} mm (oltre {most})"),
            }
        }
        SeamFit::Unmeasured => match lang {
            Lang::En => "not measured",
            Lang::It => "non misurata",
        }
        .to_owned(),
    };
    format!("{what}: {lengths}")
}

/// The lines of the seams of the cover, with their letters, from the place of `flow`. See
/// the comment inside.
fn seam_columns(c: &mut Canvas, mut lines: &[(u32, String)], flow: &mut Flow, x: f64) {
    // One column; two, side by side and a point smaller, when one does not fit what is left
    // of the page and every line fits half the width. What still does not fit goes on on the
    // next page.
    let half = COVER_WIDTH_MM / 2.0;
    let step_of = |size: f64| size * 1.35 / PT_PER_MM;
    let narrow =
        |(_, l): &(u32, String)| 9.0 + text::width(Font::Regular, 8.0, l) / PT_PER_MM <= half - 2.0;
    while !lines.is_empty() {
        let rows_of = |size: f64| {
            // A page holds a few tens of rows.
            let rows = (flow.limit - flow.y) / step_of(size) + 1e-9;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                rows.floor().clamp(0.0, 1000.0) as usize
            }
        };
        let (mut size, mut columns) = (9.0, 1);
        if lines.len() > rows_of(size) && lines.iter().all(narrow) {
            (size, columns) = (8.0, 2);
        }
        let (step, rows) = (step_of(size), rows_of(size));
        if rows == 0 {
            if !flow.room(c, step) {
                return;
            }
            continue;
        }
        let (shown, rest) = lines.split_at(lines.len().min(rows * columns));
        let per_column = shown.len().div_ceil(columns);
        for (col, lines) in (0..).zip(shown.chunks(per_column)) {
            let at_x = x + half * f64::from(col);
            for (row, (label, line)) in (1..).zip(lines) {
                let y = flow.y + step * f64::from(row);
                let at = DVec2::new(at_x + 9.0, y);
                c.text(Font::Regular, size, at, Align::Left, 0.0, line);
                // The letter in the column beside it.
                let at = DVec2::new(at_x + 2.0, y);
                let letter = letters(*label);
                c.text(Font::Bold, size, at, Align::Left, 0.0, letter.as_str());
            }
        }
        #[allow(clippy::cast_precision_loss)]
        flow.gap(step * per_column as f64);
        lines = rest;
        if !lines.is_empty() {
            if !flow.turns {
                flow.cut = true;
                return;
            }
            flow.turn(c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No allowance at all: there is nothing to sew at a distance from, and nothing to snip.
    #[test]
    fn without_allowances_the_fabric_is_cut_outside_the_line() {
        for (lang, cut) in [
            (Lang::En, "cut the fabric 1 cm outside the line"),
            (Lang::It, "taglia il tessuto 1 cm fuori dalla linea"),
        ] {
            assert!(distance_text(Some([0.0; 2]), lang).contains(cut));
            assert!(!marks_text(Some([0.0; 2]), lang).contains("3 mm"));
            assert!(!marks_text(Some([5.5, 10.0]), lang).contains("3 mm"));
            assert!(marks_text(Some([6.0, 10.0]), lang).contains("3 mm"));
        }
    }

    #[test]
    fn the_wave_keeps_the_ends_and_stays_close_to_the_length() {
        let line = [DVec2::new(5.0, 7.0), DVec2::new(205.0, 7.0)];
        let w = wavy(&line);
        assert_eq!(w[0], line[0]);
        assert!(w.last().unwrap().distance(line[1]) < 1e-9);
        // 20 waves of 10 mm, 0.8 mm high: it never leaves the band.
        assert!(
            w.iter()
                .all(|p| (p.y - 7.0).abs() <= WAVE_AMPLITUDE_MM + 1e-9)
        );
        let len: f64 = w.windows(2).map(|s| s[0].distance(s[1])).sum();
        assert!((200.0..=230.0).contains(&len), "{len}");
        // Bent edges: same ends too.
        let bent = [DVec2::ZERO, DVec2::new(100.0, 0.0), DVec2::new(100.0, 80.0)];
        let w = wavy(&bent);
        assert_eq!(w[0], bent[0]);
        assert!(w.last().unwrap().distance(bent[2]) < 1e-9);
    }

    #[test]
    fn a_centre_open_at_some_sizes_is_sewn_whole_at_the_others() {
        let open = [Opening {
            run: 3,
            open_mm: 200.0,
            total_mm: 200.0,
            whole: true,
            back: true,
            mark: None,
        }];
        let step = [SeamStep {
            kind: StepKind::Close,
            seams: 3..4,
            round: false,
        }];
        let plain = "Unisci le due met\u{E0}: cuci D con D.";
        let shut = "Il centro dietro (D) non si cuce: resta aperto per infilare il capo, l\u{EC} va \
                    la chiusura.";
        // The largest has none, or it is the one that has it.
        for (of, said) in [
            (
                [&[][..], &open],
                format!("Taglia 38: {} Taglia 54: {}", low(shut), low(plain)),
            ),
            (
                [&open, &[]],
                format!("Taglia 38: {} Taglia 54: {}", low(plain), low(shut)),
            ),
            ([&open, &open], shut.to_owned()),
            ([&[], &[]], plain.to_owned()),
        ] {
            let sizes = [(Some(54), of[0]), (Some(38), of[1])];
            assert_eq!(
                OpenCentres::new(&sizes).close_text(&step, plain, Lang::It),
                said
            );
        }
    }

    #[test]
    fn the_fabric_of_a_size_goes_on_after_its_number() {
        let open = Ok(FabricNeed {
            length_mm: 2000.0,
            ..FabricNeed::default()
        });
        let names = ["Davanti".to_owned()];
        let said = |needs: &[_]| {
            let opens = [const { OnOpen::NONE }; 3];
            fabric_by_sizes(
                needs,
                &opens,
                &[54, 46, 38],
                &names,
                Across::Waistband,
                Lang::It,
            )
            .expect("said")
        };
        let of = said(&[Err(FabricError::TooWide(0)), open, open]);
        assert!(
            of.starts_with("Taglie 38 e 46: ti serve 2 m di tela"),
            "{of}"
        );
        // The name of a piece keeps its capital.
        assert!(
            of.contains(" Taglia 54: Davanti non sta nella tela"),
            "{of}"
        );
    }

    /// The opening of a centre along two runs, the upper one all open, alone and at two sizes.
    #[test]
    fn an_opening_is_said_once_and_its_seams_after_it_in_english() {
        let run = |run, open_mm, whole| Opening {
            run,
            open_mm,
            total_mm: 550.0,
            whole,
            back: true,
            mark: None,
        };
        let of = [run(3, 340.0, true), run(5, 210.0, false)];
        let step = |seams| {
            [SeamStep {
                kind: StepKind::Close,
                seams,
                round: false,
            }]
        };
        let say = |sizes: &[(Option<u32>, &[Opening])], order: [std::ops::Range<u32>; 2]| {
            let mut open = OpenCentres::new(sizes);
            order.map(|seams| open.close_text(&step(seams), "", Lang::En))
        };
        assert_eq!(
            say(&[(None, &of)], [3..5, 5..6]),
            [
                "The centre back stays open from the finished top edge of the garment down to the \
                 circle marked \"opening\" (55 cm in all), so that you can put the garment on: the \
                 zip goes there. Do not sew D and E.",
                "Join the two halves: sew F to F from the bottom up to the circle marked \
                 \"opening\" (21 cm from the top of this seam, not from the top of the garment). \
                 Leave it open above the circle: that is the rest of the same opening.",
            ]
        );
        let two: [(_, &[Opening]); 2] = [(Some(46), &of), (Some(38), &of)];
        assert_eq!(
            say(&two, [5..6, 3..5]),
            [
                "The centre back stays open from the finished top edge of the garment down to the \
                 opening circle for your size (in all: 55 cm), so that you can put the garment \
                 on: the zip goes there. Join the two halves: sew F to F from the bottom up to the \
                 opening circle for your size (from the top of this seam, not from the top of the \
                 garment: 21 cm).",
                "Do not sew D and E: they are part of the same opening.",
            ]
        );
        // A centre of one run, all open: at the sizes that have it.
        let whole = [run(3, 340.0, true)];
        let mut open = OpenCentres::new(&[(Some(54), &[]), (Some(38), &whole)]);
        assert_eq!(
            open.close_text(&step(3..4), "Join the two halves: sew D to D.", Lang::En),
            "Size IT 38: do not sew the centre back (D): it stays open so that you can put the \
             garment on. The fastening goes there. Size IT 54: join the two halves: sew D to D."
        );
    }

    #[test]
    fn the_fabric_in_english() {
        let need = |length_mm, folded_mm, across, open_only_across| {
            Ok(FabricNeed {
                length_mm,
                folded_mm,
                across,
                open_only_across,
                ..FabricNeed::default()
            })
        };
        let names = ["Front".to_owned()];
        let say = |need| {
            fabric_sentence(need, &OnOpen::NONE, &names, Across::Waistband, Lang::En).expect("said")
        };
        let head = |long: &str| {
            format!(
                "You need {long} of fabric 140 cm wide. This includes an allowance for shrinkage."
            )
        };
        let along = "lay the pieces with the grainline along the length of the fabric.";
        assert_eq!(
            say(need(2000.0, 0.0, false, false)),
            format!(
                "{} Cut it opened out, in a single layer, and {along}",
                head("2 m")
            )
        );
        // A piece cut once and a pair on the open stretch.
        let open = OnOpen {
            pieces: vec![0, 1],
            pair: true,
            halves: false,
        };
        let two = ["Front".to_owned(), "Skirt back".to_owned()];
        let half_open = need(2310.0, 900.0, true, false);
        assert_eq!(
            fabric_sentence(half_open, &open, &two, Across::Waistband, Lang::En).expect("said"),
            format!(
                "{} Fold only the first 0.9 m in half lengthwise. Open out the rest and cut there, \
                 from a single layer: Front and Skirt back. Lay all the pieces with the grainline \
                 along the length of the fabric. On a single layer, cut a pair one at a time: turn \
                 the paper face down for the second one. Lay the waistband across the fabric.",
                head("2.4 m"),
            )
        );
        assert!(say(need(2310.0, 2200.0, true, true)).ends_with(
            " Cut the waistband after the other pieces: open the fabric out flat and lay the \
             waistband across it."
        ));
        let wide = Err(FabricError::TooWide(0));
        assert_eq!(
            fabric_by_sizes(
                &[wide, need(2000.0, 0.0, false, false)],
                &[OnOpen::NONE, OnOpen::NONE],
                &[54, 38],
                &names,
                Across::Waistband,
                Lang::En
            ),
            Some(format!(
                "Size IT 38: y{} Cut it opened out, in a single layer, and {along} Size IT 54: \
                 Front does not fit on fabric 140 cm wide: you need a wider fabric.",
                &head("2 m")[1..]
            ))
        );
        let across = across_words(
            &need(1.0, 1.0, true, false).expect("a need"),
            Across::Waistband,
            Lang::En,
        );
        assert_eq!(
            across_at_sizes(across, &[54, 38], Lang::En),
            " Sizes IT 54 and 38: lay the waistband across the fabric."
        );
        assert_eq!(
            across_at_sizes(" Il cinturino taglialo di traverso.", &[54, 38], Lang::It),
            " Taglie 54, 38: il cinturino taglialo di traverso."
        );
    }

    /// All of it is written: the lines after the third would be under the square.
    #[test]
    fn what_to_measure_fits_over_the_square() {
        for lang in [Lang::En, Lang::It] {
            for (paper, tested) in [
                (Paper::A4Tiled, None),
                (Paper::A0, Some(0)),
                (Paper::A0, Some(11)),
                (Paper::A0, None),
            ] {
                let said = scale_text(paper, tested, lang);
                let lines = text::wrap(Font::Bold, 10.5, COVER_WIDTH_MM * PT_PER_MM, &said);
                assert!(lines.len() <= 3, "{said}");
            }
        }
        assert_eq!(
            scale_text(Paper::A0, None, Lang::En),
            "Print at 100% (actual size), not fitted to the page. Before you cut, measure the grey \
             frame of the A0 sheet: it must be 82.1 cm by 116.9 cm."
        );
    }

    /// With its first letter small.
    fn low(said: &str) -> String {
        said[..1].to_lowercase() + &said[1..]
    }
}
