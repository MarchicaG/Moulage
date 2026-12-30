//! Several sizes of the garment in one print, nested in each other (M5-T09, D111).
//!
//! # What is kept of a size
//!
//! The check of the sizes ([`super::SizesScene`]) computes each size on its service engine
//! (D112) and keeps, once its table has settled, what the print of that size needs: a
//! [`SizePrint`], the pieces in the order of the seams with their outlines, cutting lines,
//! notches, centres and gathered edges, the seam table, and where the seed of each piece is
//! on its outline. A print of several sizes is then written from those, without computing
//! anything again: the engine of the UI and its table are not touched.
//!
//! # How the sizes are laid one on the other
//!
//! On the **largest** size asked, the first layer: each piece of every other size is moved,
//! in its own frame, so that the image of its seed (the point of the body the piece was made
//! with, [`crate::Pieces`]) falls on the image of the seed of the same piece in the largest.
//! A piece cut on the fold is moved so that its fold lies on the fold of the largest, and its
//! seed on that of the largest along the fold (G1 of the review of M5): the fold of the
//! fabric is one line for every size. So does a piece with a buttoned centre (M8), by the
//! line of that centre: the edges of the laps, the buttons and the buttonholes of every size
//! are then in line.
//! Moved only: no turn, no scale ([`align`]); the grain of every outline is upright, so it is
//! the same direction in every size (checked: a grain the other way is a piece that does not
//! nest). The sizes must have the same pieces, in the same order, with as many edges, the
//! fold on the same pieces, parallel, and the same seams: otherwise
//! [`SizesRefusal::Structure`]. A size whose pieces have the same ring of edges, from another one on,
//! is first turned to the numbers of the largest ([`turn`]).
//!
//! The waistbands (M8-T14) come after the pieces: they have no seed, and lie with their left
//! ends, where they start on the garment, one on the other. A band never keeps sizes from
//! nesting: the sizes that cut it at the same points share a drawing, the others have another
//! (`mou_io::pdf::strips`, D189), and a size that has not the band has none.
//!
//! The rings of a flounce (M8) are as wide and as round at every size, but not as long nor always as
//! many: the sizes cut in as many rings share a drawing, a ring on the other by the centre of its
//! arcs, and the others have another ([`ring_strips`]). They come right after the pieces.
//!
//! The facings (M8), and the bags of the pockets after them, come between the two, as pieces like any other: every size has the same
//! parts, or the print is refused ([`SizesRefusal::Structure`]). They lie with the first point
//! of their sewn edge on that of the largest.
//!
//! # What is drawn for each size, and what once
//!
//! For each size: the cutting line, in its own line (continuous for the largest, then
//! dashes and dots, `mou_io::pdf::SIZE_DASHES_MM`) and never along the fold, its number
//! along it, the darts (lips and caps) and the notches. Once, on the largest: the seam line, the letters, the grain, the
//! name, the marks of the fold, the gathered edges; on the cover the pieces, the seams with
//! the order of sewing (lengths of the largest) and a legend of the lines. The fabric is said
//! for every size. A waistband has the same long sides at every size: of the others, the line
//! where they end and the notches (`mou_io::pdf`, M8-T16).

mod turn;

use std::borrow::Cow;

use glam::DVec2;
use mou_io::lang::Lang;
use mou_io::pdf::{
    BandStrip, Bands, CentreMark, Collars, Edging, Facings, Flies, Flounces, Laps, NestedSizes,
    Opening, Pockets, PrintMeta, Zips, same_letters,
};
use mou_pattern::allowance::{CutLine, NotchMark};
use mou_pattern::outline::PatternPiece;
use mou_pattern::seams::SeamTable;
use mou_pattern::sheet::{
    Layer, Paper as SheetPaper, PrintCentre, PrintGather, PrintPiece, Sheet, SheetError,
    SheetWorkspace, layout_layers,
};

use super::collars::{COLLAR_PARTS, CollarCut};
use crate::doc::Document;
use crate::lines::CurveId;
use crate::pieces::{PieceId, Pieces};
use crate::update::{NotPrintable, PdfPagesView, PrintWarning, SizesRefusal};

/// A grain of another size is the grain of the largest if the sine of the angle between them
/// is below this: an outline draws it upright, so they are parallel to the last bit.
pub const GRAIN_PARALLEL_SIN: f64 = 1e-9;
/// The fold of another size lies on the fold of the largest if the sine of the angle between
/// them is below this: the outline of a piece with a centre turns its chord upright (D50), so
/// they are parallel to the rounding; 1e-7 is 0.1 µm on a metre of fold.
pub const FOLD_PARALLEL_SIN: f64 = 1e-7;

/// Why a size cannot be laid on the largest: see [`align`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mismatch {
    /// Another number of pieces, or another piece in a place of the list.
    Pieces,
    /// The piece has another number of edges, its grain is not that of the largest, or its
    /// fold is not (one has it and the other not, or they are not parallel the same way).
    Piece(PieceId),
}

/// What [`align`] reads of a piece of a size: the piece, its number of edges, the image of
/// its seed, its grain line and the stretch of its cutting line on the fold and the chord of its
/// buttoned centre, in its own frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NestPiece {
    pub id: PieceId,
    pub edges: u32,
    pub seed: DVec2,
    pub grain: [DVec2; 2],
    pub fold: Option<[DVec2; 2]>,
    pub centre: Option<[DVec2; 2]>,
}

/// How far each piece of `other` is moved, in its own frame, to lie on the piece of `main`
/// (the largest size): `out[i]` is added to every point of piece `i`, which takes its seed onto
/// that of `main[i]`; for a piece on the fold, its fold onto the line of the fold of `main[i]`
/// and its seed onto that of `main[i]` along it; the same for a buttoned centre. A translation and nothing else, so the grain
/// stays as it is: it must be parallel to that of `main[i]` (within [`GRAIN_PARALLEL_SIN`])
/// and the same way up, and the folds parallel (within [`FOLD_PARALLEL_SIN`]) and the same way.
///
/// # Errors
///
/// [`Mismatch`] if the pieces are not the same ones, in the same order, with as many edges
/// and the grain the same way; `out` is then unspecified.
pub fn align(
    main: &[NestPiece],
    other: &[NestPiece],
    out: &mut Vec<DVec2>,
) -> Result<(), Mismatch> {
    out.clear();
    if main.len() != other.len() || main.iter().zip(other).any(|(a, b)| a.id != b.id) {
        return Err(Mismatch::Pieces);
    }
    for (a, b) in main.iter().zip(other) {
        let (da, db) = (a.grain[1] - a.grain[0], b.grain[1] - b.grain[0]);
        let (la, lb) = (da.length(), db.length());
        let parallel = la > 0.0
            && lb > 0.0
            && (da.perp_dot(db) / (la * lb)).abs() <= GRAIN_PARALLEL_SIN
            && da.dot(db) > 0.0;
        if a.edges != b.edges || !parallel {
            return Err(Mismatch::Piece(a.id));
        }
        let mut shift = a.seed - b.seed;
        match (a.fold, b.fold) {
            (None, None) => {
                // A buttoned centre lies on that of the largest, as a fold does. It never keeps
                // the sizes from nesting: a hem let down may turn its chord a little.
                if let (Some(ca), Some(cb)) = (a.centre, b.centre) {
                    let across = (ca[1] - ca[0]).perp().normalize_or_zero();
                    let middle = |c: [DVec2; 2]| c[0].midpoint(c[1]);
                    shift += across * across.dot(middle(ca) - (middle(cb) + shift));
                }
            }
            (Some(fa), Some(fb)) => {
                let (da, db) = (fa[1] - fa[0], fb[1] - fb[0]);
                let (la, lb) = (da.length(), db.length());
                // The fold runs in the order of the outline (counter-clockwise, see
                // `CutLine::fold`): two folds the opposite way have the piece on the other
                // side of the fold, a mirror and not a translation (N7 of the review M5-2).
                if !(la > 0.0
                    && lb > 0.0
                    && (da.perp_dot(db) / (la * lb)).abs() <= FOLD_PARALLEL_SIN
                    && da.dot(db) > 0.0)
                {
                    return Err(Mismatch::Piece(a.id));
                }
                // Across the fold: the fold of the size on that of the largest.
                let across = da.perp() / la;
                shift += across * across.dot(fa[0] - (fb[0] + shift));
            }
            _ => return Err(Mismatch::Piece(a.id)),
        }
        if !shift.is_finite() {
            return Err(Mismatch::Piece(a.id));
        }
        out.push(shift);
    }
    Ok(())
}

/// A piece of a size, as printed: see [`SizePrint`].
#[derive(Debug, Clone)]
pub struct PrintCopy {
    pub(crate) id: PieceId,
    /// The outline as printed (lengthened, opened).
    pub(crate) piece: PatternPiece,
    pub(crate) cut: CutLine,
    pub(crate) marks: Vec<NotchMark>,
    pub(crate) centre: Vec<Option<PrintCentre>>,
    pub(crate) gather: Vec<Option<PrintGather>>,
    pub(crate) mirrored_pair: bool,
    /// The image of the seed on the outline; `None` if it was not found (then the lower end
    /// of the grain stands for it, in every size).
    pub(crate) seed: Option<DVec2>,
}

impl Default for PrintCopy {
    fn default() -> Self {
        Self {
            id: PieceId(0),
            piece: PatternPiece::new(),
            cut: CutLine::new(),
            marks: Vec::new(),
            centre: Vec::new(),
            gather: Vec::new(),
            mirrored_pair: false,
            seed: None,
        }
    }
}

/// Why a size does not print, as its table says it once settled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SizeBlock {
    Blocked(NotPrintable),
    Warning(PrintWarning),
}

/// What the print of one size needs, kept by the check of the sizes. See the
/// [module docs](self). Its buffers are reused from one check to the next.
#[derive(Debug, Clone, Default)]
pub struct SizePrint {
    /// `Some`: the size does not print (and `pieces` is empty).
    pub(crate) block: Option<SizeBlock>,
    /// The notes of its table (`snug`, `loose`): printed, said in `exportReady`.
    pub(crate) notes: Vec<PrintWarning>,
    /// In the order of the seams.
    pub(crate) pieces: Vec<PrintCopy>,
    pub(crate) seams: SeamTable,
    /// Some piece has a hem: the order of sewing ends with it.
    pub(crate) hem: bool,
    /// Where the middle of the body is on the pieces, for a garment drawn without the mirror.
    pub(crate) middles: Vec<CentreMark>,
    /// The opening left to put the garment on (D116), one per run of the centre.
    pub(crate) openings: Vec<Opening>,
    /// The closures the user chose (M8-T09) at this size, `piece` as in `pieces`.
    pub(crate) closures: super::closures::ClosureSet,
    /// The slits at the hem (M8) at this size, as `closures`.
    pub(crate) slits: super::closures::ClosureSet,
    /// The waistbands (M8-T14) at this size, `piece` as in `pieces`; printed after them.
    pub(crate) bands: super::bands::BandSet,
    /// The facings (M8) at this size, as `bands`; printed before them.
    pub(crate) facings: super::facings::FacingSet,
    /// The pockets (M8) at this size and their bags, printed between the facings and the bands.
    pub(crate) pockets: super::closures::pockets::PocketSet,
    pub(crate) bags: super::pockets::PocketCuts,
    /// The laps of the buttoned centres (M8) at this size, `piece` as in `pieces`.
    pub(crate) laps: super::laps::LapSet,
    /// The flies (M8) at this size, `piece` as in `pieces`.
    pub(crate) flies: super::fly::FlySet,
    /// The shirt collars (M10) at this size, `piece` as in `pieces`, printed between the flies and the
    /// bands.
    pub(crate) collars: super::collars::CollarSet,
    /// The flounce (M8) at this size, `piece` as in `pieces`; its rings are printed right after them.
    pub(crate) flounces: super::flounces::FlounceSet,
    /// Whether it can be put on at this size (M8-T05).
    pub(crate) entry: Option<super::entry::Entry>,
}

impl SizePrint {
    /// Writes the names of the pieces that are no region of the body: those copied are in the
    /// language of the engine that computed the size.
    pub(crate) fn set_names(&mut self, doc_pieces: &Pieces, lang: Lang) {
        let pieces = &self.pieces;
        let of = |piece: u32, out: &mut String| {
            if let Some(of) = pieces.get(piece as usize) {
                super::pattern::write_name(doc_pieces, of.id, lang, out);
            }
        };
        self.flounces.set_names(lang);
        self.facings.set_names(self.entry.as_ref(), of, lang);
        self.laps.set_names(of, lang);
        self.bags.set_names(&self.pockets, lang);
        self.flies.set_names(lang);
        self.collars.set_names(lang);
        self.bands.set_names(lang);
    }

    /// Whether the garment can be put on at this size (M8-T05).
    pub fn entry(&self) -> Option<&super::entry::Entry> {
        self.entry.as_ref()
    }

    /// The waistbands at this size (M8-T14), with the pieces to cut.
    pub fn bands(&self) -> &super::bands::BandSet {
        &self.bands
    }

    /// The facings at this size (M8), with the pieces to cut.
    pub fn facings(&self) -> &super::facings::FacingSet {
        &self.facings
    }

    /// The flounce at this size (M8), with the rings to cut.
    pub fn flounces(&self) -> &super::flounces::FlounceSet {
        &self.flounces
    }

    /// The parts of the facings as [`align`] reads them: under the id of their piece of the
    /// garment, which is the one to look at if they do not nest.
    fn nest_facings(&self) -> impl Iterator<Item = NestPiece> + '_ {
        self.facings.parts().iter().map(|p| NestPiece {
            id: self
                .pieces
                .get(p.of as usize)
                .map_or(PieceId(u32::MAX), |of| of.id),
            edges: u32::try_from(p.piece.edges.len()).unwrap_or(u32::MAX),
            seed: p.anchor(),
            grain: p.piece.grain,
            fold: p.cut.fold,
            centre: None,
        })
    }

    /// The pieces of the fly, as [`SizePrint::nest_facings`]: on the top of the centre.
    fn nest_flies(&self) -> impl Iterator<Item = NestPiece> + '_ {
        self.flies.parts().iter().map(|p| NestPiece {
            id: self
                .pieces
                .get(p.of as usize)
                .map_or(PieceId(u32::MAX), |of| of.id),
            edges: u32::try_from(p.piece.edges.len()).unwrap_or(u32::MAX),
            seed: p.anchor,
            grain: p.piece.grain,
            fold: p.cut.fold,
            centre: None,
        })
    }

    /// The bags of the pockets, as [`SizePrint::nest_facings`].
    fn nest_bags(&self) -> impl Iterator<Item = NestPiece> + '_ {
        self.bags.parts().iter().map(|p| NestPiece {
            id: self
                .pieces
                .get(p.of as usize)
                .map_or(PieceId(u32::MAX), |of| of.id),
            edges: u32::try_from(p.piece.edges.len()).unwrap_or(u32::MAX),
            seed: p.anchor(),
            grain: p.piece.grain,
            fold: None,
            centre: None,
        })
    }

    /// The facings of the laps, as [`SizePrint::nest_facings`]: the upper ends of their borders lie
    /// on each other.
    fn nest_laps(&self) -> impl Iterator<Item = NestPiece> + '_ {
        self.laps.parts().iter().map(|p| {
            let border = p.piece.edges.first().map_or(0, |e| e.line.end);
            let top = p.piece.points.get(border.saturating_sub(1) as usize);
            NestPiece {
                id: self.lap_piece(p).unwrap_or(PieceId(u32::MAX)),
                edges: u32::try_from(p.piece.edges.len()).unwrap_or(u32::MAX),
                seed: top.copied().unwrap_or(DVec2::ZERO),
                grain: p.piece.grain,
                fold: None,
                centre: None,
            }
        })
    }

    /// The piece of the garment the facing `part` of a lap is of.
    fn lap_piece(&self, part: &super::laps::LapFacingCut) -> Option<PieceId> {
        let lap = self.laps.laps().get(part.lap as usize)?;
        self.pieces.get(lap.piece as usize).map(|p| p.id)
    }

    /// The chord of the first buttoned centre of a piece, in the order of the outline.
    fn buttoned_centre(&self, of: &PrintCopy) -> Option<[DVec2; 2]> {
        let mut held = self.laps.held();
        let lap = held.find(|l| {
            let piece = self.pieces.get(l.piece as usize);
            piece.is_some_and(|p| p.id == of.id)
        })?;
        let line = of.piece.edges.get(lap.edge as usize)?.line.clone();
        let points = of
            .piece
            .points
            .get(line.start as usize..line.end as usize)?;
        Some([*points.first()?, *points.last()?])
    }

    fn nest_pieces(&self, seeds: &[bool]) -> Vec<NestPiece> {
        self.pieces
            .iter()
            .zip(seeds)
            .map(|(p, &seed)| NestPiece {
                id: p.id,
                edges: u32::try_from(p.piece.edges.len()).unwrap_or(u32::MAX),
                seed: p.seed.filter(|_| seed).unwrap_or(p.piece.grain[0]),
                grain: p.piece.grain,
                fold: p.cut.fold,
                centre: self.buttoned_centre(p),
            })
            .chain(self.nest_facings())
            .chain(self.nest_laps())
            .chain(self.nest_bags())
            .chain(self.nest_flies())
            .collect()
    }
}

/// Which facings two sizes have, on which lines and in how many parts, is the same.
fn same_facings(a: &SizePrint, b: &SizePrint) -> bool {
    let of = |p: &SizePrint| -> Vec<(u32, usize)> {
        let held = p.facings.held();
        held.map(|f| (f.curve.0, f.piece.parts.len())).collect()
    };
    of(a) == of(b)
}

/// The first piece of `a` whose laps are not those of `b`: on the same edges, as wide, and held or
/// refused alike. `None` if all are the same.
fn other_laps(a: &SizePrint, b: &SizePrint) -> Option<PieceId> {
    let key = |l: &super::laps::GarmentLap| {
        let wide = l.button_mm.to_bits();
        (l.piece, l.edge, wide, l.problem.is_none())
    };
    let (own, other) = (a.laps.laps(), b.laps.laps());
    let differs = |k: &usize| own.get(*k).map(key) != other.get(*k).map(key);
    let k = (0..own.len().max(other.len())).find(differs)?;
    let lap = own.get(k).or_else(|| other.get(k))?;
    a.pieces.get(lap.piece as usize).map(|p| p.id)
}

/// Which pockets two sizes have, on which lines and on which sides, is the same.
fn same_pockets(a: &SizePrint, b: &SizePrint) -> bool {
    let of = |p: &SizePrint| -> Vec<_> {
        let held = p.pockets.pockets.iter().filter(|p| p.problem.is_none());
        held.map(|p| (p.curve, p.sides)).collect()
    };
    of(a) == of(b)
}

/// Whether two sizes have a fly on the same lines, and hold or refuse it alike.
fn same_flies(a: &SizePrint, b: &SizePrint) -> bool {
    let of = |p: &SizePrint| -> Vec<_> {
        let curve = |k: u32| p.closures.closures.get(k as usize).map(|c| c.curve);
        let all = p.flies.flies().iter();
        all.map(|f| (curve(f.closure), f.problem.is_none()))
            .collect()
    };
    of(a) == of(b)
}

/// Why a print is refused when its pieces cannot be laid on the sheets.
/// `rings`: how many pieces of the flounce come after those of the garment; no layout refuses one.
fn not_laid(err: SheetError, main: &SizePrint, rings: usize) -> NotPrintable {
    let id = |k: u32| {
        let k = k as usize;
        let of = || {
            let of = |of: u32| main.pieces.get(of as usize).map(|p| p.id);
            let facings = main.facings.parts().iter().map(|p| of(p.of));
            let laps = main.laps.parts().iter().map(|p| main.lap_piece(p));
            let bags = main.bags.parts().iter().map(|p| of(p.of));
            let flies = main.flies.parts().iter().map(|p| of(p.of));
            let mut extras = facings.chain(laps).chain(bags).chain(flies);
            extras.nth(k.checked_sub(main.pieces.len() + rings)?)?
        };
        main.pieces.get(k).map(|p| p.id).or_else(of)
    };
    match err {
        SheetError::TooLarge(k) => id(k).map_or(NotPrintable::TooManyPages {}, |piece| {
            NotPrintable::TooLarge { piece }
        }),
        SheetError::NotFinite(k) => id(k).map_or(NotPrintable::TooManyPages {}, |piece| {
            NotPrintable::NotFlattened { piece }
        }),
        SheetError::TooManyPages => NotPrintable::TooManyPages {},
    }
}

/// The same seams: as many, with the same letters, kinds and sides.
fn same_seams(a: &SeamTable, b: &SeamTable) -> bool {
    a.seams.len() == b.seams.len()
        && a.seams.iter().zip(&b.seams).all(|(x, y)| {
            x.label == y.label
                && x.kind == y.kind
                && x.sides
                    .iter()
                    .zip(&y.sides)
                    .all(|(s, t)| s.piece == t.piece && s.edge == t.edge && s.twin == t.twin)
        })
}

/// What moves each size onto the largest (none for the largest), in the order of `layers`;
/// refused if a size is blocked or warns, or does not nest. Some pieces are needed.
fn shifts(layers: &[(u32, &SizePrint)]) -> Result<Vec<Vec<DVec2>>, SizesRefusal> {
    for &(size, print) in layers.iter().rev() {
        match print.block {
            Some(SizeBlock::Blocked(why)) => return Err(SizesRefusal::Blocked { size, why }),
            Some(SizeBlock::Warning(warning)) => {
                return Err(SizesRefusal::Warning { size, warning });
            }
            None => {}
        }
    }
    let Some(&(_, main)) = layers.first() else {
        return Err(SizesRefusal::Paper {
            why: NotPrintable::NoPieces {},
        });
    };
    if main.pieces.is_empty() {
        return Err(SizesRefusal::Paper {
            why: NotPrintable::NoPieces {},
        });
    }
    // A seed is used for a piece only if every size found it: otherwise the grain for all.
    let seeds: Vec<bool> = (0..main.pieces.len())
        .map(|i| {
            layers
                .iter()
                .all(|(_, p)| p.pieces.get(i).is_some_and(|c| c.seed.is_some()))
        })
        .collect();
    let main_nest = main.nest_pieces(&seeds);
    let mut shifts: Vec<Vec<DVec2>> = vec![Vec::new()];
    // Which sizes go with it is for who has them all (`Engine::print_nested`).
    let other = |size, piece| SizesRefusal::Structure {
        size,
        with: layers[0].0,
        piece,
        goes: Vec::new(),
    };
    for &(size, print) in layers.iter().skip(1).rev() {
        let mut shift = Vec::new();
        if let Some(piece) = other_laps(main, print) {
            return Err(other(size, Some(piece)));
        }
        align(&main_nest, &print.nest_pieces(&seeds), &mut shift).map_err(|m| {
            let piece = match m {
                Mismatch::Pieces => None,
                Mismatch::Piece(id) => Some(id),
            };
            other(size, piece)
        })?;
        if !same_seams(&main.seams, &print.seams)
            || !same_facings(main, print)
            || !same_pockets(main, print)
            || !same_flies(main, print)
        {
            return Err(other(size, None));
        }
        shifts.push(shift);
    }
    // Pushed from the smallest: back to the order of the layers.
    shifts[1..].reverse();
    Ok(shifts)
}

/// The sizes of [`turn::aligned`], as the rest reads them.
fn borrowed<'a>(layers: &'a [(u32, Cow<'_, SizePrint>)]) -> Vec<(u32, &'a SizePrint)> {
    layers.iter().map(|(size, p)| (*size, &**p)).collect()
}

/// Whether the two sizes print together as far as their pieces go: neither is stopped alone, and
/// those of one lie on those of the other.
pub(crate) fn nests(a: (u32, &SizePrint), b: (u32, &SizePrint)) -> bool {
    let layers = turn::aligned(&if a.0 > b.0 { [a, b] } else { [b, a] });
    shifts(&borrowed(&layers)).is_ok()
}

/// The waistbands of every size for the PDF, a band with the same letter at each.
fn bands_of(layers: &[(u32, &SizePrint)], seams: &SeamTable) -> Vec<Bands> {
    let mut out: Vec<Bands> = layers
        .iter()
        .map(|(_, p)| super::bands::print_bands(&p.bands))
        .collect();
    same_letters(
        &mut out,
        u32::try_from(seams.seams.len()).unwrap_or(u32::MAX),
    );
    out
}

/// The facings of every size for the PDF, a facing with the same letter at each: after those of
/// `bands`, the waistbands any size has.
fn facings_of(layers: &[(u32, &SizePrint)], seams: &SeamTable, bands: &[&Bands]) -> Vec<Facings> {
    let last = bands.iter().flat_map(|b| &b.bands).map(|b| b.label).max();
    let first = last.map_or(u32::try_from(seams.seams.len()).unwrap_or(u32::MAX), |l| {
        l.saturating_add(1)
    });
    let one = |(_, print): &(u32, &SizePrint)| {
        let mut of = super::facings::print_facings(&print.facings, print.entry());
        let held = of.facings.iter_mut().filter(|f| f.refused.is_none());
        for (label, facing) in (first..).zip(held) {
            facing.label = label;
        }
        of
    };
    layers.iter().map(one).collect()
}

/// The borders of a size the cover says how to finish.
fn edging_of(print: &SizePrint) -> Vec<Edging> {
    let (entry, bands, facings) = (print.entry(), &print.bands, &print.facings);
    let others = (&print.flounces, &print.collars);
    super::print_edging(entry, bands, facings, &print.laps, others).collect()
}

/// The first letter after those of `bands` and of `facings`.
fn after_facings(seams: &SeamTable, bands: &[&Bands], facings: &[&Facings]) -> u32 {
    let bands = bands.iter().flat_map(|b| &b.bands).map(|b| b.label);
    let held = facings.iter().flat_map(|f| &f.facings);
    let held = held.filter(|f| f.refused.is_none()).map(|f| f.label);
    let last = bands.chain(held).max();
    last.map_or(u32::try_from(seams.seams.len()).unwrap_or(u32::MAX), |l| {
        l.saturating_add(1)
    })
}

/// The laps of every size for the PDF, a lap with the same letter at each, from `first` on, and
/// the first letter after them.
fn laps_of(layers: &[(u32, &SizePrint)], first: u32) -> (Vec<Laps>, u32) {
    let mut last = first;
    let one = |(_, print): &(u32, &SizePrint)| {
        let mut of = super::laps::print_laps(&print.laps, &print.facings);
        let held = of.laps.iter_mut().filter(|l| l.refused.is_none());
        for (label, lap) in (first..).zip(held) {
            lap.label = label;
            last = last.max(label.saturating_add(1));
        }
        of
    };
    let laps = layers.iter().map(one).collect();
    (laps, last)
}

/// The pockets of every size for the PDF, a pocket with the same letter at each, from `first` on.
fn pockets_of(layers: &[(u32, &SizePrint)], first: u32) -> Vec<Pockets> {
    let one = |(_, print): &(u32, &SizePrint)| {
        let mut of = super::pockets::print_pockets(&print.pockets, &print.bags);
        let held = of.pockets.iter_mut().filter(|p| p.refused.is_none());
        for (label, pocket) in (first..).zip(held) {
            pocket.label = label;
        }
        of
    };
    layers.iter().map(one).collect()
}

/// The flies of every size for the PDF; the pockets have their letters from `first` on, and a fly
/// the next ones, as on the table.
fn flies_of(layers: &[(u32, &SizePrint)], first: u32) -> Vec<Flies> {
    let bags = layers.first().map_or(0, |(_, p)| {
        let all = p.pockets.pockets.iter();
        all.filter(|p| p.problem.is_none()).count()
    });
    let first = first.saturating_add(u32::try_from(bags).unwrap_or(u32::MAX));
    let one = |(_, p): &(u32, &SizePrint)| {
        let mut of = super::fly::print_flies(&p.flies, &p.closures);
        let held = of.flies.iter_mut().filter(|f| f.refused.is_none());
        for (label, fly) in (first..).zip(held) {
            fly.label = label;
        }
        of
    };
    layers.iter().map(one).collect()
}

/// The names of the garment's pieces on the print.
fn print_names(main: &SizePrint, doc: &Document, lang: Lang) -> Vec<String> {
    let name = |p: &PrintCopy| super::pattern::print_name(&doc.pieces, p.id, lang);
    main.pieces.iter().map(name).collect()
}

/// The flounce of every size for the PDF, which gives them one letter.
fn flounces_of(layers: &[(u32, &SizePrint)]) -> Vec<Flounces> {
    let one =
        |(_, p): &(u32, &SizePrint)| super::flounces::print_flounces(&p.flounces, p.pieces.len());
    layers.iter().map(one).collect()
}

/// The shirt collars of every size for the PDF.
fn collars_of(layers: &[(u32, &SizePrint)]) -> Vec<Collars> {
    let one = |(_, p): &(u32, &SizePrint)| super::collars::print_collars(&p.collars);
    layers.iter().map(one).collect()
}

/// The zips of every size, or its slits.
fn zips_of(
    layers: &[(u32, &SizePrint)],
    of: fn(&SizePrint) -> &super::closures::ClosureSet,
) -> Vec<Zips> {
    let each = layers.iter().map(|(_, p)| super::print_zips(of(p)));
    each.collect()
}

/// The pieces of the collars of a nested print: of each line that has one at some size, the stand and
/// the collar.
fn collar_strips(collars: &[&Collars]) -> Vec<(CurveId, usize)> {
    let held = collars.iter().flat_map(|c| &c.collars);
    let held = held.filter(|c| c.refused.is_none()).map(|c| c.id);
    let mut lines: Vec<u32> = held.collect();
    lines.sort_unstable();
    lines.dedup();
    let parts = |line| (0..COLLAR_PARTS).map(move |part| (CurveId(line), part));
    lines.into_iter().flat_map(parts).collect()
}

/// What piece `part` of the collar of `line` is cut as at a size, if that has it.
fn collar_cut(print: &SizePrint, (line, part): (CurveId, usize)) -> Option<&CollarCut> {
    let set = &print.collars;
    let of = |cut: &&CollarCut| set.collars()[cut.collar as usize].curve == line;
    set.parts().iter().filter(of).nth(part)
}

/// What `strip` is cut as at layer `k`, if that size has it.
fn strip_cut<'a>(
    layers: &[(u32, &'a SizePrint)],
    k: usize,
    strip: &BandStrip,
) -> Option<&'a super::bands::BandCut> {
    let part = (*strip.at.get(k)?)?;
    layers.get(k)?.1.bands.parts().get(part)
}

/// A ring of the flounce in a nested print: that of the sizes cut in as many.
struct RingStrip {
    /// Which of the rings of each of those sizes.
    part: usize,
    /// For each layer, whether it is one of them.
    held: Vec<bool>,
    /// The first of them, the largest: it is drawn whole, and the others lie on it.
    base: usize,
}

/// The rings of the flounce of every size: those of the largest first. If every size has as many,
/// they are those of each, in their order.
fn ring_strips(layers: &[(u32, &SizePrint)]) -> Vec<RingStrip> {
    let count = |k: usize| layers[k].1.flounces.cuts().len();
    let mut out = Vec::new();
    for base in 0..layers.len() {
        let rings = count(base);
        if (0..base).any(|k| count(k) == rings) {
            continue;
        }
        let held: Vec<bool> = (0..layers.len()).map(|k| count(k) == rings).collect();
        out.extend((0..rings).map(|part| RingStrip {
            part,
            held: held.clone(),
            base,
        }));
    }
    out
}

impl RingStrip {
    /// What it is cut as at layer `k`, if that size has it.
    fn cut<'a>(
        &self,
        layers: &[(u32, &'a SizePrint)],
        k: usize,
    ) -> Option<&'a super::flounces::FlounceCut> {
        let held = *self.held.get(k)?;
        held.then(|| layers[k].1.flounces.cuts().get(self.part))?
    }
}

/// Puts in the shifts of every size those of the rings of the flounce, after those of the `pieces`
/// of the garment: the centres of their arcs lie on that of the size the ring is drawn at.
fn shift_rings(
    layers: &[(u32, &SizePrint)],
    rings: &[RingStrip],
    pieces: usize,
    shifts: &mut [Vec<DVec2>],
) {
    for (k, shift) in shifts.iter_mut().enumerate() {
        let by = rings.iter().map(|ring| {
            let centre = |k| ring.cut(layers, k).map(|c| c.centre);
            let by = centre(ring.base).zip(centre(k));
            by.map_or(DVec2::ZERO, |(a, b)| a - b)
        });
        shift.splice(pieces..pieces, by);
    }
}

/// Adds to the shifts of every size those of the `collars`, which are drawn from their front end on
/// and are not moved, and those of the strips of the bands: their left ends lie on that of the size the
/// strip is drawn at.
fn shift_strips(
    layers: &[(u32, &SizePrint)],
    collars: usize,
    strips: &[BandStrip],
    shifts: &mut [Vec<DVec2>],
) {
    // The left end is the lower one.
    let left = |k, strip: &BandStrip| strip_cut(layers, k, strip).map(|cut| cut.piece.bbox[1].y);
    let pieces = layers.first().map_or(0, |(_, p)| {
        let extras = p.facings.parts().len() + p.laps.parts().len() + p.bags.parts().len();
        p.pieces.len() + extras + p.flies.parts().len() + collars
    });
    for (k, shift) in shifts.iter_mut().enumerate() {
        shift.resize(pieces, DVec2::ZERO);
        shift.extend(strips.iter().map(|strip| {
            let by = left(strip.base, strip).zip(left(k, strip));
            DVec2::new(0.0, by.map_or(0.0, |(a, b)| a - b))
        }));
    }
}

/// The pieces of every size: those of the garment, with `names`, then the rings of the flounce, `none`
/// where a size has not one, then the parts of the facings,
/// with the names of the largest, then the facings of the laps, then the bags of the pockets and the pieces of the
/// fly, then those of the collars and the strips of the bands,
/// `none` where a size has not one.
fn pieces_of<'a>(
    layers: &[(u32, &'a SizePrint)],
    (names, rings): (&'a [String], &'a [RingStrip]),
    (collars, strips): (&[(CurveId, usize)], &[BandStrip]),
    none: PrintPiece<'a>,
) -> Vec<Vec<PrintPiece<'a>>> {
    let facings = layers.first().map_or(&[][..], |(_, p)| p.facings.parts());
    let laps = layers.first().map_or(&[][..], |(_, p)| p.laps.parts());
    layers
        .iter()
        .enumerate()
        .map(|(k, (_, print))| {
            print
                .pieces
                .iter()
                .zip(names)
                .map(|(p, name)| PrintPiece {
                    piece: &p.piece,
                    cut_line: &p.cut,
                    notches: &p.marks,
                    name,
                    mirrored_pair: p.mirrored_pair,
                    centre: if p.centre.len() == p.piece.edges.len() {
                        &p.centre
                    } else {
                        &[]
                    },
                    gather: &p.gather,
                })
                .chain(rings.iter().map(|ring| {
                    ring.cut(layers, k)
                        .map_or(none, super::flounces::FlounceCut::print)
                }))
                .chain(
                    facings
                        .iter()
                        .zip(print.facings.parts())
                        .map(|(main, part)| PrintPiece {
                            name: main.print().name,
                            ..part.print()
                        }),
                )
                .chain(
                    laps.iter()
                        .zip(print.laps.parts())
                        .map(|(main, part)| PrintPiece {
                            name: main.print().name,
                            ..part.print()
                        }),
                )
                .chain(
                    print
                        .bags
                        .parts()
                        .iter()
                        .map(super::pockets::PocketCut::print),
                )
                .chain(print.flies.parts().iter().map(super::fly::FlyCut::print))
                .chain(
                    collars
                        .iter()
                        .map(|own| collar_cut(print, *own).map_or(none, CollarCut::print)),
                )
                .chain(strips.iter().map(|strip| {
                    strip_cut(layers, k, strip).map_or(none, super::bands::BandCut::print)
                }))
                .collect()
        })
        .collect()
}

/// Writes the PDF of the sizes `layers` nested (size and what it prints, from the largest)
/// into `out`, on `paper`, with the names of the pieces of `doc`; the number of pages. See
/// the [module docs](self). Allocates: it is not a frame.
///
/// # Errors
///
/// [`SizesRefusal`]: the first size, from the smallest, that is blocked or warns; then the
/// first that does not nest on the largest; then the paper. `out` is then empty.
#[cold]
#[inline(never)]
pub(crate) fn write_nested(
    layers: &[(u32, &SizePrint)],
    paper: SheetPaper,
    doc: &Document,
    meta: &PrintMeta<'_>,
    mut out: Option<&mut Vec<u8>>,
) -> Result<PdfPagesView, SizesRefusal> {
    if let Some(out) = &mut out {
        out.clear();
    }
    let layers = turn::aligned(layers);
    let layers = &borrowed(&layers)[..];
    let mut shifts = shifts(layers)?;
    let main = layers[0].1;

    let names = print_names(main, doc, meta.lang);
    let bands = bands_of(layers, &main.seams);
    let bands: Vec<_> = bands.iter().collect();
    let strips = mou_io::pdf::strips(&bands);
    let collars = collars_of(layers);
    let collars: Vec<_> = collars.iter().collect();
    let own_collars = collar_strips(&collars);
    shift_strips(layers, own_collars.len(), &strips, &mut shifts);
    let rings = ring_strips(layers);
    shift_rings(layers, &rings, main.pieces.len(), &mut shifts);
    let (no_piece, no_cut) = (PatternPiece::new(), CutLine::new());
    let none = PrintPiece {
        piece: &no_piece,
        cut_line: &no_cut,
        notches: &[],
        name: "",
        mirrored_pair: false,
        centre: &[],
        gather: &[],
    };
    let lists = pieces_of(layers, (&names, &rings), (&own_collars, &strips), none);
    let nested: Vec<Layer<'_>> = lists
        .iter()
        .zip(&shifts)
        .map(|(pieces, shift)| Layer { pieces, shift })
        .collect();
    let sizes: Vec<u32> = layers.iter().map(|&(size, _)| size).collect();
    let mut sheet = Sheet::new();
    if let Err(err) = layout_layers(&nested, paper, &mut SheetWorkspace::new(), &mut sheet) {
        let why = not_laid(err, main, rings.len());
        return Err(SizesRefusal::Paper { why });
    }
    let (zips, slits) = (
        zips_of(layers, |p| &p.closures),
        zips_of(layers, |p| &p.slits),
    );
    let [zips, slits] = [&zips, &slits].map(|of| of.iter().collect::<Vec<&Zips>>());
    let entries = layers.iter().map(|(_, p)| super::print_entry(p.entry()));
    let entries: Vec<_> = entries.collect();
    let entries: Vec<_> = entries.iter().map(Option::as_ref).collect();
    let edging: Vec<_> = layers.iter().map(|(_, p)| edging_of(p)).collect();
    let edging: Vec<_> = edging.iter().map(Vec::as_slice).collect();
    let facings = facings_of(layers, &main.seams, &bands);
    let facings: Vec<&Facings> = facings.iter().collect();
    let (laps, last) = laps_of(layers, after_facings(&main.seams, &bands, &facings));
    let pockets = pockets_of(layers, last);
    let pockets: Vec<&Pockets> = pockets.iter().collect();
    let laps: Vec<_> = laps.iter().collect();
    let flies = flies_of(layers, last);
    let flies: Vec<_> = flies.iter().collect();
    let flounces = flounces_of(layers);
    let flounces: Vec<_> = flounces.iter().collect();
    let meta = PrintMeta {
        hem: main.hem,
        openings: &main.openings,
        centres: &main.middles,
        entry: entries[0],
        edging: edging[0],
        zips: zips[0],
        slits: slits[0],
        bands: bands[0],
        facings: facings[0],
        pockets: pockets[0],
        laps: laps[0],
        flies: flies[0],
        collars: collars[0],
        flounces: flounces[0],
        ..*meta
    };
    let openings: Vec<&[Opening]> = layers.iter().map(|(_, p)| p.openings.as_slice()).collect();
    let hems: Vec<bool> = layers.iter().map(|(_, p)| p.hem).collect();
    let sizes = NestedSizes {
        sizes: &sizes,
        hems: &hems,
        openings: &openings,
        zips: &zips,
        slits: &slits,
        entries: &entries,
        edging: &edging,
        bands: &bands,
        facings: &facings,
        pockets: &pockets,
        laps: &laps,
        flies: &flies,
        collars: &collars,
        flounces: &flounces,
    };
    write_layers(&nested, &sizes, &main.seams, &sheet, &meta, out)
}

/// The end of [`write_nested`]: the file of the layers on `sheet`, or its pages.
fn write_layers(
    nested: &[Layer<'_>],
    sizes: &NestedSizes<'_>,
    seams: &SeamTable,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    mut out: Option<&mut Vec<u8>>,
) -> Result<PdfPagesView, SizesRefusal> {
    let done = match &mut out {
        Some(out) => mou_io::pdf::write_nested_pdf(nested, sizes, seams, sheet, meta, out),
        None => mou_io::pdf::count_nested_pages(nested, sizes, seams, sheet, meta)
            .map(mou_io::pdf::PageCount::total),
    };
    let done = done.map(|pages| PdfPagesView::of(pages, sheet));
    done.map_err(|err| {
        // The layout is of these layers: never.
        tracing::error!(%err, "the nested PDF was not written");
        if let Some(out) = out {
            out.clear();
        }
        SizesRefusal::Paper {
            why: NotPrintable::NoPieces {},
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn piece(id: u32, edges: u32, seed: DVec2, grain: [DVec2; 2]) -> NestPiece {
        NestPiece {
            id: PieceId(id),
            edges,
            seed,
            grain,
            fold: None,
            centre: None,
        }
    }

    fn v() -> impl Strategy<Value = DVec2> {
        (-800.0..800.0_f64, -800.0..800.0_f64).prop_map(|(x, y)| DVec2::new(x, y))
    }

    proptest! {
        /// The pieces of a size are moved and nothing else: every point of a piece moved by
        /// its shift keeps its distances and its directions to every other, the seed falls
        /// on the seed of the largest, and the grain stays parallel to its own and to that of
        /// the largest.
        #[test]
        fn aligning_only_moves(
            seeds in prop::collection::vec((v(), v(), 50.0..900.0_f64, v()), 1..6),
            points in prop::collection::vec(v(), 2..12),
        ) {
            let main: Vec<NestPiece> = seeds
                .iter()
                .enumerate()
                .map(|(i, &(s, g, len, _))| {
                    piece(u32::try_from(i).unwrap(), 5, s, [g, g + DVec2::new(0.0, -len)])
                })
                .collect();
            let other: Vec<NestPiece> = seeds
                .iter()
                .enumerate()
                .map(|(i, &(_, g, len, s))| {
                    let g = g * 0.9 + DVec2::splat(3.0);
                    piece(u32::try_from(i).unwrap(), 5, s, [g, g + DVec2::new(0.0, -len * 1.1)])
                })
                .collect();
            let mut out = Vec::new();
            prop_assert!(align(&main, &other, &mut out).is_ok());
            prop_assert_eq!(out.len(), main.len());
            for ((a, b), &shift) in main.iter().zip(&other).zip(&out) {
                // The seed of the size on that of the largest.
                prop_assert!((b.seed + shift - a.seed).length() <= 1e-9);
                // A translation: differences of points are the same, to rounding.
                let moved: Vec<DVec2> = points.iter().map(|&p| p + shift).collect();
                for (p, q) in points.iter().zip(&moved) {
                    for (r, s) in points.iter().zip(&moved) {
                        prop_assert!(((s - q) - (r - p)).length() <= 1e-9);
                    }
                }
                // The grain moved is parallel to itself and to that of the largest.
                let g = [b.grain[0] + shift, b.grain[1] + shift];
                let (dg, db, da) = (g[1] - g[0], b.grain[1] - b.grain[0], a.grain[1] - a.grain[0]);
                prop_assert!(dg.perp_dot(db).abs() <= 1e-9 * dg.length() * db.length());
                prop_assert!(dg.perp_dot(da).abs() <= 1e-9 * dg.length() * da.length());
            }
        }

        /// A piece on the fold: its fold moved lies on the line of the fold of the largest, and
        /// its seed on the seed of the largest along the fold; still only moved.
        #[test]
        fn a_fold_lies_on_the_fold(
            (sa, sb) in (v(), v()),
            (fa, fb) in (v(), v()),
            (la, lb) in (100.0..900.0_f64, 100.0..900.0_f64),
            angle in -3.1..3.1_f64,
        ) {
            let dir = DVec2::new(angle.sin(), -angle.cos());
            let g = [DVec2::ZERO, DVec2::new(0.0, -300.0)];
            let mut main = piece(2, 6, sa, g);
            main.fold = Some([fa, fa + dir * la]);
            let mut other = piece(2, 6, sb, g);
            other.fold = Some([fb, fb + dir * lb]);
            let mut out = Vec::new();
            prop_assert!(align(&[main], &[other], &mut out).is_ok());
            let shift = out[0];
            for end in [fb, fb + dir * lb] {
                let d = end + shift - fa;
                prop_assert!(d.perp_dot(dir).abs() <= 1e-9, "off the fold by {}", d.perp_dot(dir));
            }
            prop_assert!((sb + shift - sa).dot(dir).abs() <= 1e-9);
        }

        /// A fold on one size only, or folds not parallel, do not nest.
        #[test]
        fn a_fold_alone_or_turned_does_not_nest(angle in 0.001..3.1_f64) {
            let g = [DVec2::ZERO, DVec2::new(0.0, -300.0)];
            let mut main = piece(4, 5, DVec2::ZERO, g);
            main.fold = Some([DVec2::ZERO, DVec2::new(0.0, -400.0)]);
            let alone = piece(4, 5, DVec2::ONE, g);
            prop_assert_eq!(align(&[main], &[alone], &mut Vec::new()), Err(Mismatch::Piece(PieceId(4))));
            prop_assert_eq!(align(&[alone], &[main], &mut Vec::new()), Err(Mismatch::Piece(PieceId(4))));
            let mut turned = alone;
            turned.fold = Some([DVec2::ZERO, DVec2::new(angle.sin(), -angle.cos()) * 400.0]);
            prop_assert_eq!(align(&[main], &[turned], &mut Vec::new()), Err(Mismatch::Piece(PieceId(4))));
        }

        /// A grain that is not that of the largest, or the other way up, does not nest.
        #[test]
        fn a_grain_turned_does_not_nest(angle in 0.001..3.1_f64, len in 50.0..900.0_f64) {
            let main = [piece(3, 4, DVec2::ZERO, [DVec2::ZERO, DVec2::new(0.0, -len)])];
            let dir = DVec2::new(angle.sin(), -angle.cos());
            let other = [piece(3, 4, DVec2::ONE, [DVec2::ZERO, dir * len])];
            prop_assert_eq!(
                align(&main, &other, &mut Vec::new()),
                Err(Mismatch::Piece(PieceId(3)))
            );
        }
    }

    /// Sizes whose laps are not on the same edges, as wide and held alike do not print together:
    /// the refusal names the piece.
    #[test]
    fn sizes_with_other_laps_do_not_nest() {
        use crate::update::LapProblem;
        let size = |laps: &[(u32, u32, f64, bool)]| {
            let mut print = SizePrint {
                pieces: vec![PrintCopy::default(), PrintCopy::default()],
                ..SizePrint::default()
            };
            for (k, copy) in (7..).zip(&mut print.pieces) {
                copy.id = PieceId(k);
                copy.piece.grain = [DVec2::ZERO, DVec2::new(0.0, -300.0)];
            }
            for &(piece, edge, mm, held) in laps {
                let lap = print.laps.push();
                (lap.piece, lap.edge, lap.button_mm) = (piece, edge, mm);
                if !held {
                    lap.refuse(LapProblem::Short);
                }
            }
            print
        };
        let largest = size(&[(0, 2, 12.0, true), (1, 3, 12.0, true)]);
        let with = |other: &SizePrint| shifts(&[(54, &largest), (38, other)]).map(|_| ());
        assert_eq!(with(&largest.clone()), Ok(()));
        let refused = |piece| {
            let piece = Some(PieceId(piece));
            Err(SizesRefusal::Structure {
                size: 38,
                with: 54,
                piece,
                goes: Vec::new(),
            })
        };
        for (laps, piece) in [
            // Too short for two buttons at this size alone.
            (&[(0, 2, 12.0, true), (1, 3, 12.0, false)][..], 8),
            (&[(0, 2, 20.0, true), (1, 3, 12.0, true)], 7),
            (&[(0, 1, 12.0, true), (1, 3, 12.0, true)], 7),
            (&[(0, 2, 12.0, true)], 8),
            (&[], 7),
        ] {
            assert_eq!(with(&size(laps)), refused(piece), "{laps:?}");
        }
    }

    /// A buttoned centre lies on that of the largest, the seeds level along it, and refuses
    /// nothing.
    #[test]
    fn a_buttoned_centre_lies_on_that_of_the_largest() {
        let grain = [DVec2::ZERO, DVec2::new(0.0, -100.0)];
        let mut main = piece(4, 4, DVec2::new(60.0, -200.0), grain);
        let mut other = piece(4, 4, DVec2::new(50.0, -180.0), grain);
        let mut out = Vec::new();
        assert_eq!(align(&[main], &[other], &mut out), Ok(()));
        assert_eq!(out, [DVec2::new(10.0, -20.0)]);
        main.centre = Some([DVec2::ZERO, DVec2::new(0.0, -400.0)]);
        assert_eq!(align(&[main], &[other], &mut out), Ok(()));
        assert_eq!(out, [DVec2::new(10.0, -20.0)]);
        other.centre = Some([DVec2::new(3.0, 10.0), DVec2::new(3.0, -350.0)]);
        assert_eq!(align(&[main], &[other], &mut out), Ok(()));
        assert!(out[0].distance(DVec2::new(-3.0, -20.0)) < 1e-9, "{out:?}");
    }

    /// Two folds parallel but the opposite way (the piece on the other side of the fold, a
    /// mirror) do not nest, as a grain the other way up (N7 of the review M5-2).
    #[test]
    fn a_fold_the_other_way_does_not_nest() {
        let g = [DVec2::ZERO, DVec2::new(0.0, -300.0)];
        let mut main = piece(5, 5, DVec2::ZERO, g);
        main.fold = Some([DVec2::ZERO, DVec2::new(0.0, -400.0)]);
        let mut same = piece(5, 5, DVec2::ONE, g);
        same.fold = Some([DVec2::new(3.0, 10.0), DVec2::new(3.0, -350.0)]);
        assert_eq!(align(&[main], &[same], &mut Vec::new()), Ok(()));
        let mut back = same;
        back.fold = Some([DVec2::new(3.0, -350.0), DVec2::new(3.0, 10.0)]);
        assert_eq!(
            align(&[main], &[back], &mut Vec::new()),
            Err(Mismatch::Piece(PieceId(5)))
        );
    }

    #[test]
    fn other_pieces_or_edges_do_not_nest() {
        let g = [DVec2::ZERO, DVec2::new(0.0, -300.0)];
        let main = [piece(1, 4, DVec2::ZERO, g), piece(2, 6, DVec2::ONE, g)];
        let mut out = Vec::new();
        assert_eq!(
            align(&main, &main[..1], &mut out),
            Err(Mismatch::Pieces),
            "a piece fewer"
        );
        let swapped = [main[1], main[0]];
        assert_eq!(align(&main, &swapped, &mut out), Err(Mismatch::Pieces));
        let edges = [main[0], piece(2, 7, DVec2::ONE, g)];
        assert_eq!(
            align(&main, &edges, &mut out),
            Err(Mismatch::Piece(PieceId(2)))
        );
        assert_eq!(align(&main, &main, &mut out), Ok(()));
        assert_eq!(out, vec![DVec2::ZERO; 2]);
    }
}
