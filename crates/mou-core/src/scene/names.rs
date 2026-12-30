//! The names of the pieces to cut that are no region of the body (M9): a waistband, the facings,
//! the bags of the pockets, the pieces of a fly. The words are of [`mou_io::lang`], so the table
//! and the print say the same.
//!
//! They depend on the language and on the names of the pieces of the garment, the geometry does
//! not: they are written with the view, into the buffers they have, and never make two sets of
//! pieces differ.

use mou_io::lang::{DerivedPiece, Lang};

/// The name of a derived piece: what it is, then how many to cut.
#[derive(Clone, Debug, Default)]
pub struct CutName {
    text: String,
    /// Where how many to cut starts.
    bare: usize,
}

/// Any two are equal: see the [module docs](self).
impl PartialEq for CutName {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// "Waistband, cut 1 + interfacing": all of it, what the table says.
impl std::ops::Deref for CutName {
    type Target = str;

    fn deref(&self) -> &str {
        &self.text
    }
}

impl std::fmt::Display for CutName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self)
    }
}

impl CutName {
    /// Writes the name of `piece`; `of` that of the piece of the garment it goes along.
    pub(super) fn write(&mut self, piece: DerivedPiece, of: impl FnOnce(&mut String), lang: Lang) {
        self.text.clear();
        piece.write_name(&mut self.text, of, lang);
        self.bare = self.text.len();
        self.text.push_str(piece.copies(lang));
    }

    /// "Waistband": the print says itself how many to cut.
    pub fn bare(&self) -> &str {
        self.text.get(..self.bare).unwrap_or(&self.text)
    }
}
