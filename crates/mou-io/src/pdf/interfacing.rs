//! The interfacing on the cover: one length for every piece that is cut in it, the one the table says
//! ([`mou_pattern::interfacing`]).

use mou_pattern::interfacing::{INTERFACING_WIDE_MM, Interfaced, interfacing_mm};
use mou_pattern::sheet::PrintPiece;

use super::{
    COVER_WIDTH_MM, Canvas, Copies, Flow, Font, Lang, Nest, PT_PER_MM, PrintMeta, band, collar,
    copies_of, facing, fly, lang, lap, text,
};

/// How print piece `i` of `pieces` is cut in interfacing; `None` for one that is not.
fn interfaced(
    pieces: &[PrintPiece<'_>],
    i: usize,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) -> Option<Interfaced> {
    let (piece, count) = (&pieces[i], pieces.len());
    if piece.piece.is_empty() {
        return None;
    }
    let of = |copies, either_way| Some(Interfaced::new(piece.cut_line, copies, either_way));
    if i + band::strip_count(meta.bands, nest) >= count {
        if band::is_casing(meta, nest, i, count) {
            return None;
        }
        let copies = if band::is_cuff(meta, nest, i, count) {
            2
        } else {
            1
        };
        return of(copies, true);
    }
    // Of the two of a collar and of its stand only one has it.
    if collar::part_of(meta, nest, i, count).is_some() {
        return of(1, false);
    }
    let after = facing::after_parts(meta, nest);
    let faces = facing::part_index(meta.facings, i, count, after).is_some()
        || lap::part_of(meta, nest, i, count).is_some()
        || matches!(
            fly::part_of(meta, nest, i, count),
            Some((_, fly::Part::Facing))
        );
    let copies = if copies_of(piece) == Copies::Pair {
        2
    } else {
        1
    };
    faces.then(|| of(copies, false)).flatten()
}

/// The length of interfacing to buy, mm: that of the size that takes the most; 0 without any.
fn length_mm(pieces: &[PrintPiece<'_>], meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) -> f64 {
    let mut boxes = Vec::new();
    let mut of = |pieces: &[PrintPiece<'_>]| {
        let parts = (0..pieces.len()).filter_map(|i| interfaced(pieces, i, meta, nest));
        interfacing_mm(parts, &mut boxes)
    };
    match nest {
        Some(nest) => {
            (nest.layers.iter()).fold(0.0, |most, layer| f64::max(most, of(layer.pieces)))
        }
        None => of(pieces),
    }
}

/// The section of the cover, after the fabric; nothing if no piece is cut in it.
pub(super) fn section(
    c: &mut Canvas,
    pieces: &[PrintPiece<'_>],
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    flow: &mut Flow,
    x: f64,
) {
    let long = length_mm(pieces, meta, nest);
    if long <= 0.0 {
        return;
    }
    // Ten centimetres at a time, as fabric is bought.
    let long = lang::cm((long / 100.0 - 1e-6).ceil() * 100.0, meta.lang);
    let wide = lang::cm(INTERFACING_WIDE_MM, meta.lang);
    let (title, said) = match meta.lang {
        Lang::En => (
            "Fusible interfacing",
            format!(
                "You need about {long} of fusible interfacing {wide} wide, the light kind that you \
                 stick on with an iron. This is enough for all the pieces that have it in the list \
                 above: cut them with the same pattern pieces."
            ),
        ),
        Lang::It => (
            "Tela adesiva",
            format!(
                "Ti servono circa {long} di tela adesiva alta {wide}, quella leggera che si attacca \
                 con il ferro da stiro. Bastano per tutti i pezzi che la portano nell'elenco qui \
                 sopra: tagliala con gli stessi pezzi di carta."
            ),
        ),
    };
    flow.title(c, x, title);
    for part in text::wrap(Font::Regular, 9.0, COVER_WIDTH_MM * PT_PER_MM, &said) {
        flow.line(c, Font::Regular, 9.0, x, &part);
    }
    flow.gap(3.0);
}
