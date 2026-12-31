//! Pieces in the document (D32, D39).
//!
//! A piece is a seed, a point on the body, plus a name: the piece is the region of the cut
//! body that contains the seed. Regions, status and area are derived and never stored here.
//!
//! Layout: structure of arrays sorted by id, `(id, seed, name)`. Removing a piece and putting
//! it back with the same id restores the arrays exactly, so two documents with the same
//! content compare equal.
//!
//! Invariants, checked by [`Pieces::check_invariants`] and enforced by every edit and by
//! deserialization:
//! - ids are strictly increasing and at most [`PieceId::MAX`];
//! - every seed is valid and canonical ([`Anchor::validated`]);
//! - every name passes [`check_piece_name`].
//!
//! The settings of the cutting live beside the pieces and outlive them (D39): the seam
//! allowance per piece and line and the hem drop per line in [`Edges`], the pieces cut as a
//! mirrored pair in [`Mirrored`].

use serde::ser::SerializeSeq;
use serde::{Deserialize, Serialize, Serializer};
use ts_rs::TS;

use crate::bands::{Bands, BandsError};
use crate::closures::{Closure, Closures, ClosuresError, Pocket, Slit};
use crate::edit::{Edit, EditError};
use crate::flounces::{Flounce, FlounceSpec, Flounces, FlouncesError};
use crate::lines::{Anchor, CurveId};

/// Id of a piece. Assigned by the engine, monotonic and never reused in a session (D21, D32).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub struct PieceId(pub u32);

impl PieceId {
    /// Largest accepted id: `MAX + 1` never overflows, as for [`NodeId::MAX`](crate::NodeId::MAX).
    pub const MAX: Self = Self(u32::MAX - 1);

    /// Colour of the piece, `0xRRGGBB` in sRGB (the CSS hex value): a fixed palette indexed
    /// by the id, so consecutive pieces differ and a piece keeps its colour through undo.
    pub const fn color(self) -> u32 {
        PIECE_PALETTE[self.0 as usize % PIECE_PALETTE.len()]
    }

    /// [`PieceId::color`] in linear RGB, for the renderer (theme colours are linear, D6).
    pub fn color_linear(self) -> [f32; 3] {
        let c = self.color();
        [c >> 16, c >> 8, c].map(|channel| srgb_to_linear((channel & 0xff) as u8))
    }
}

/// Colours of the pieces, `0xRRGGBB` sRGB. Mid tones that read on the light body and under
/// the dark ink of the lines, away from the accent, hover and snap colours of the theme.
pub const PIECE_PALETTE: [u32; 10] = [
    0x003A_7BD5, // blue
    0x004F_A36C, // green
    0x00D9_534F, // red
    0x008E_6CC9, // violet
    0x002B_A5A5, // teal
    0x00D8_B03A, // mustard
    0x00D4_6FA6, // pink
    0x007F_9C3A, // olive
    0x009B_6A4A, // brown
    0x005A_6FB0, // slate
];

/// The sRGB transfer function, inverted.
fn srgb_to_linear(channel: u8) -> f32 {
    let c = f32::from(channel) / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// `true` if the two anchors have the same bits.
fn same_bits(a: Anchor, b: Anchor) -> bool {
    a.face == b.face && a.u.to_bits() == b.u.to_bits() && a.v.to_bits() == b.v.to_bits()
}

/// Longest accepted name, in Unicode scalar values (what the UI field counts).
pub const PIECE_NAME_MAX_CHARS: usize = 40;

/// Checks a piece name: at most [`PIECE_NAME_MAX_CHARS`] characters, none of them a control
/// character (newlines and tabs included). The empty name is valid: the UI then shows a
/// default one.
///
/// # Errors
/// [`EditError::InvalidName`] if the name breaks a rule.
pub fn check_piece_name(name: &str) -> Result<(), EditError> {
    // A byte length within the limit already bounds the characters; count only beyond it.
    let too_long =
        name.len() > PIECE_NAME_MAX_CHARS && name.chars().nth(PIECE_NAME_MAX_CHARS).is_some();
    if too_long || name.chars().any(char::is_control) {
        return Err(EditError::InvalidName);
    }
    Ok(())
}

/// A piece borrowed from [`Pieces`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PieceRef<'a> {
    pub id: PieceId,
    /// The point the user touched: the piece is the region that contains it.
    pub seed: Anchor,
    pub name: &'a str,
}

/// How many times a piece is cut (D38): the print says "taglia 2, uno in specchio" for a
/// mirrored pair. A key: the UI turns it into words (D8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Copies {
    /// Cut once (a piece on the centre line, or one drawn on both sides of the body).
    #[default]
    One,
    /// Cut twice, the second mirrored: the left and right of a body drawn on one side.
    MirroredPair,
}

/// The pieces cut as a mirrored pair ([`Copies::MirroredPair`]); every other piece is cut
/// once. A setting of the cutting like [`Edges`]: it names a piece by id, is set only on an
/// existing piece and outlives it (D39), so the undo of a removal finds it.
///
/// Invariant (edits and deserialization): ids strictly increasing, at most [`PieceId::MAX`].
/// JSON: the ids, `[2, 5]`; the document leaves it out when empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<PieceId>", into = "Vec<PieceId>")]
pub struct Mirrored(Vec<PieceId>);

impl Mirrored {
    /// `true` if every piece is cut once.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The ids, strictly increasing.
    pub fn ids(&self) -> &[PieceId] {
        &self.0
    }

    /// How many times piece `id` is cut.
    pub fn copies(&self, id: PieceId) -> Copies {
        if self.0.binary_search(&id).is_ok() {
            Copies::MirroredPair
        } else {
            Copies::One
        }
    }

    /// Sets the copies of `id`, which the document has checked; returns the inverse.
    pub(crate) fn set(&mut self, id: PieceId, copies: Copies) -> Option<Edit> {
        let old = self.copies(id);
        match (self.0.binary_search(&id), copies) {
            (Err(i), Copies::MirroredPair) => self.0.insert(i, id),
            (Ok(i), Copies::One) => {
                self.0.remove(i);
            }
            _ => return None,
        }
        Some(Edit::SetPieceCopies { id, copies: old })
    }
}

impl TryFrom<Vec<PieceId>> for Mirrored {
    type Error = PiecesError;

    fn try_from(ids: Vec<PieceId>) -> Result<Self, PiecesError> {
        for (i, &id) in ids.iter().enumerate() {
            if i > 0 && ids[i - 1] >= id {
                return Err(PiecesError::Order { id: id.0 });
            }
            if id > PieceId::MAX {
                return Err(PiecesError::Piece {
                    id: id.0,
                    error: EditError::OutOfRange,
                });
            }
        }
        Ok(Self(ids))
    }
}

impl From<Mirrored> for Vec<PieceId> {
    fn from(m: Mirrored) -> Self {
        m.0
    }
}

/// Why a [`Pieces`] value breaks an invariant. Reported by [`Pieces::check_invariants`] and
/// by deserialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PiecesError {
    #[error("piece ids must be strictly increasing; piece {id} breaks the order")]
    Order { id: u32 },
    #[error("piece {id}: {error}")]
    Piece { id: u32, error: EditError },
    #[error("inconsistent internal layout")]
    Layout,
}

/// The pieces of a document. See the module documentation for layout and invariants.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(try_from = "Vec<PieceRepr<String>>")]
pub struct Pieces {
    ids: Vec<PieceId>,
    seeds: Vec<Anchor>,
    names: Vec<String>,
}

impl Pieces {
    /// `true` if there are no pieces.
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// Number of pieces.
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// Piece ids, strictly increasing.
    pub fn ids(&self) -> &[PieceId] {
        &self.ids
    }

    /// Seeds, parallel to [`Pieces::ids`].
    pub fn seeds(&self) -> &[Anchor] {
        &self.seeds
    }

    /// Position of piece `id` in [`Pieces::ids`].
    pub fn index(&self, id: PieceId) -> Option<usize> {
        self.ids.binary_search(&id).ok()
    }

    /// Piece `id`.
    pub fn get(&self, id: PieceId) -> Option<PieceRef<'_>> {
        self.index(id).map(|i| self.at(i))
    }

    /// Piece at position `index` of [`Pieces::ids`].
    ///
    /// # Panics
    /// If `index >= len()`.
    pub fn at(&self, index: usize) -> PieceRef<'_> {
        PieceRef {
            id: self.ids[index],
            seed: self.seeds[index],
            name: &self.names[index],
        }
    }

    /// All pieces, by increasing id.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = PieceRef<'_>> + '_ {
        (0..self.len()).map(|i| self.at(i))
    }

    /// Largest piece id, if any. An id allocator restarts from here plus one (D21).
    pub fn max_id(&self) -> Option<PieceId> {
        self.ids.last().copied()
    }

    /// Checks every invariant listed in the module documentation.
    ///
    /// # Errors
    /// The first broken invariant, piece by piece: order, id range, seed, name.
    pub fn check_invariants(&self) -> Result<(), PiecesError> {
        if self.seeds.len() != self.ids.len() || self.names.len() != self.ids.len() {
            return Err(PiecesError::Layout);
        }
        for (i, piece) in self.iter().enumerate() {
            let id = piece.id;
            if i > 0 && self.ids[i - 1] >= id {
                return Err(PiecesError::Order { id: id.0 });
            }
            let fail = |error| PiecesError::Piece { id: id.0, error };
            if id > PieceId::MAX {
                return Err(fail(EditError::OutOfRange));
            }
            let canonical = piece.seed.validated().map_err(fail)?;
            if !same_bits(canonical, piece.seed) {
                return Err(fail(EditError::InvalidAnchor));
            }
            check_piece_name(piece.name).map_err(fail)?;
        }
        Ok(())
    }

    // Edits. Each validates everything before changing anything and returns the inverse, or
    // `None` if it has no effect. Payload first, then ids against the document (the model
    // test relies on the order).

    pub(crate) fn add(
        &mut self,
        id: PieceId,
        seed: Anchor,
        name: &str,
    ) -> Result<Option<Edit>, EditError> {
        if id > PieceId::MAX {
            return Err(EditError::OutOfRange);
        }
        let seed = seed.validated()?;
        check_piece_name(name)?;
        let Err(index) = self.ids.binary_search(&id) else {
            return Err(EditError::IdInUse);
        };
        self.ids.insert(index, id);
        self.seeds.insert(index, seed);
        self.names.insert(index, name.to_owned());
        Ok(Some(Edit::RemovePiece { id }))
    }

    pub(crate) fn remove(&mut self, id: PieceId) -> Result<Option<Edit>, EditError> {
        let index = self.index(id).ok_or(EditError::UnknownId)?;
        self.ids.remove(index);
        let seed = self.seeds.remove(index);
        let name = self.names.remove(index);
        Ok(Some(Edit::AddPiece {
            id,
            seed,
            name: Box::new(name),
        }))
    }

    pub(crate) fn set_name(&mut self, id: PieceId, name: &str) -> Result<Option<Edit>, EditError> {
        check_piece_name(name)?;
        let index = self.index(id).ok_or(EditError::UnknownId)?;
        if self.names[index] == name {
            return Ok(None);
        }
        let old = std::mem::replace(&mut self.names[index], name.to_owned());
        Ok(Some(Edit::SetPieceName { id, name: old }))
    }
}

// JSON (D8): `[{"id":1,"seed":{"face":7,"u":0.2,"v":0.3},"name":"Davanti"}]`. Serialization
// borrows; deserialization goes through `PieceRepr` and rejects anything that breaks an
// invariant.

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PieceRepr<S> {
    id: PieceId,
    seed: Anchor,
    name: S,
}

impl TryFrom<Vec<PieceRepr<String>>> for Pieces {
    type Error = PiecesError;

    fn try_from(repr: Vec<PieceRepr<String>>) -> Result<Self, PiecesError> {
        let mut pieces = Self {
            ids: Vec::with_capacity(repr.len()),
            seeds: Vec::with_capacity(repr.len()),
            names: Vec::with_capacity(repr.len()),
        };
        for p in repr {
            // `-0.0` is read as `0.0`, as for the nodes.
            let seed = p
                .seed
                .validated()
                .map_err(|error| PiecesError::Piece { id: p.id.0, error })?;
            pieces.ids.push(p.id);
            pieces.seeds.push(seed);
            pieces.names.push(p.name);
        }
        pieces.check_invariants()?;
        Ok(pieces)
    }
}

impl Serialize for Pieces {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.len()))?;
        for p in self.iter() {
            seq.serialize_element(&PieceRepr {
                id: p.id,
                seed: p.seed,
                name: p.name,
            })?;
        }
        seq.end()
    }
}

/// One edge of a piece: all of its outline that runs along line `curve` (D37). Coarser than
/// one stretch between two junctions, but it does not break when a node is inserted. Where
/// several lines run together the stretch belongs to the oldest one (the smallest id), the
/// `curve` of the stretches on the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EdgeKey {
    pub piece: PieceId,
    pub curve: CurveId,
}

/// What the edge of a piece along a centre of the body is (D49): the edge with
/// `EdgeKey { piece, curve: CurveId::CENTRE_FRONT | CurveId::CENTRE_BACK }`. A key: the UI
/// turns it into words ("Piega", "Cucitura", "Aperto").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum CentreKind {
    /// On the fold of the fabric: no seam, no margin, the piece cut once and whole.
    Fold,
    /// Sewn to its twin, the mirrored piece: a seam with its margin.
    Seam,
    /// A free edge with its margin.
    Open,
    /// Buttoned (M8, `docs/plans/M8-bottoni.md`): flattened straight as a fold and cut twice as a
    /// seam, a free edge with a lap beyond it. The diameter of the buttons, whole mm from
    /// [`BUTTON_MIN_MM`] to [`BUTTON_MAX_MM`]; how many they are and where is derived.
    #[cfg_attr(feature = "schema", schemars(skip))]
    Buttons { mm: u8 },
}

/// The smallest button, mm across.
pub const BUTTON_MIN_MM: u8 = 8;
/// The largest button, mm across.
pub const BUTTON_MAX_MM: u8 = 30;

impl CentreKind {
    /// The kind of a centre edge without a setting (D49): the fold, but the centre back is
    /// a seam when the piece touches both centres (one piece has no two folds).
    /// `touches_both` is derived (the cut knows it), so a setting equal to this default can
    /// be stored; the only one never stored is the fold on the centre front, the default
    /// whatever the cut ([`Edges::centre`]).
    pub const fn default_for(curve: CurveId, touches_both: bool) -> Self {
        if touches_both && curve.0 == CurveId::CENTRE_BACK.0 {
            Self::Seam
        } else {
            Self::Fold
        }
    }

    /// The buttons of the centre, mm across; `None` for every other kind.
    pub const fn button_mm(self) -> Option<u8> {
        match self {
            Self::Buttons { mm } => Some(mm),
            Self::Fold | Self::Seam | Self::Open => None,
        }
    }

    /// `self`, if its buttons are of a size there is.
    ///
    /// # Errors
    /// [`EditError::OutOfRange`].
    pub(crate) fn validated(self) -> Result<Self, EditError> {
        match self {
            Self::Buttons { mm } if !(BUTTON_MIN_MM..=BUTTON_MAX_MM).contains(&mm) => {
                Err(EditError::OutOfRange)
            }
            kind => Ok(kind),
        }
    }
}

/// Seam allowance of an edge without a setting, mm (D37).
pub const DEFAULT_ALLOWANCE_MM: f64 = 10.0;
/// Largest seam allowance, mm (D37); the smallest is 0.
pub const MAX_ALLOWANCE_MM: f64 = 50.0;
/// Longest hem drop, mm (plan M2-T24); 0 is no drop, the default.
pub const MAX_DROP_MM: f64 = 1500.0;
/// Largest spread ratio of an edge (D51): the opened edge at most six times its length (a
/// full circle skirt from a narrow waist). The smallest is 1, no opening, the default. The
/// same value as `mou_pattern::spread::SPREAD_MAX`.
pub const MAX_SPREAD: f64 = 6.0;
/// Largest fan of an opened hem, degrees (D59): the whole circle. The smallest is above 0;
/// a hem without one is closed.
pub const MAX_FAN_DEG: f64 = 360.0;

/// Checks a seam allowance and gives it back as stored: `-0.0` becomes `0.0`.
///
/// # Errors
/// [`EditError::NotFinite`], or [`EditError::OutOfRange`] outside `[0, MAX_ALLOWANCE_MM]`.
pub fn validate_allowance(mm: f64) -> Result<f64, EditError> {
    validate_mm(mm, MAX_ALLOWANCE_MM)
}

/// Checks a hem drop and gives it back as stored: `-0.0` becomes `0.0`.
///
/// # Errors
/// [`EditError::NotFinite`], or [`EditError::OutOfRange`] outside `[0, MAX_DROP_MM]`.
pub fn validate_drop(mm: f64) -> Result<f64, EditError> {
    validate_mm(mm, MAX_DROP_MM)
}

/// Checks a spread ratio (D51): finite and in `[1, MAX_SPREAD]`.
///
/// # Errors
/// [`EditError::NotFinite`], or [`EditError::OutOfRange`] outside `[1, MAX_SPREAD]`.
pub fn validate_spread(ratio: f64) -> Result<f64, EditError> {
    if !ratio.is_finite() {
        Err(EditError::NotFinite)
    } else if !(1.0..=MAX_SPREAD).contains(&ratio) {
        Err(EditError::OutOfRange)
    } else {
        Ok(ratio)
    }
}

/// Checks the fan of an opened hem (D59): finite and in `(0, MAX_FAN_DEG]` degrees.
///
/// # Errors
/// [`EditError::NotFinite`], or [`EditError::OutOfRange`] outside `(0, MAX_FAN_DEG]`.
pub fn validate_fan(deg: f64) -> Result<f64, EditError> {
    if !deg.is_finite() {
        Err(EditError::NotFinite)
    } else if deg <= 0.0 || deg > MAX_FAN_DEG {
        Err(EditError::OutOfRange)
    } else {
        Ok(deg)
    }
}

fn validate_mm(mm: f64, max: f64) -> Result<f64, EditError> {
    if !mm.is_finite() {
        Err(EditError::NotFinite)
    } else if !(0.0..=max).contains(&mm) {
        Err(EditError::OutOfRange)
    } else {
        Ok(mm + 0.0)
    }
}

/// Why an [`Edges`] value breaks an invariant. Reported by [`Edges::check_invariants`] and by
/// deserialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EdgesError {
    #[error(
        "seam allowances must be by strictly increasing piece and line; {piece}/{curve} breaks the order"
    )]
    AllowanceOrder { piece: u32, curve: u32 },
    #[error("seam allowance of piece {piece} along line {curve}: {error}")]
    Allowance {
        piece: u32,
        curve: u32,
        error: EditError,
    },
    #[error("hem drops must be by strictly increasing line; line {curve} breaks the order")]
    DropOrder { curve: u32 },
    #[error("hem drop along line {curve}: {error}")]
    Drop { curve: u32, error: EditError },
    #[error(
        "centre kinds must be by strictly increasing piece and centre; {piece}/{curve} breaks the order"
    )]
    CentreOrder { piece: u32, curve: u32 },
    #[error("centre kind of piece {piece} along line {curve}: {error}")]
    Centre {
        piece: u32,
        curve: u32,
        error: EditError,
    },
    #[error(
        "spread ratios must be by strictly increasing piece and line; {piece}/{curve} breaks the order"
    )]
    SpreadOrder { piece: u32, curve: u32 },
    #[error("spread ratio of piece {piece} along line {curve}: {error}")]
    Spread {
        piece: u32,
        curve: u32,
        error: EditError,
    },
    #[error(
        "gathered edges must be by strictly increasing piece and line; {piece}/{curve} breaks the order"
    )]
    GatheredOrder { piece: u32, curve: u32 },
    #[error("gathered edge of piece {piece} along line {curve}: {error}")]
    Gathered {
        piece: u32,
        curve: u32,
        error: EditError,
    },
    #[error("hem fans must be by strictly increasing line; line {curve} breaks the order")]
    FanOrder { curve: u32 },
    #[error("hem fan along line {curve}: {error}")]
    Fan { curve: u32, error: EditError },
    #[error(transparent)]
    Closures(#[from] ClosuresError),
    #[error(transparent)]
    Bands(#[from] BandsError),
    #[error(transparent)]
    Flounces(#[from] FlouncesError),
    #[error("inconsistent internal layout")]
    Layout,
}

/// The settings of the edges of the pieces (D37, D39, D49, D51): a seam allowance per
/// [`EdgeKey`], a hem drop per line, a [`CentreKind`] per edge along a centre of the body, a
/// spread ratio per edge, the edges gathered and the fan of an opened hem per line (D59).
/// Only the settings that differ from the default are stored: an edge without one has
/// [`DEFAULT_ALLOWANCE_MM`], ratio 1 and is not gathered, a line without one no drop and a
/// closed hem, a centre edge without one its [`CentreKind::default_for`].
///
/// A fan is the target of the whole hem of a line in degrees, counted between the two sides
/// after the opening; the ratio of each piece that reaches it is derived (per piece and per
/// size), never stored. A fan names a line of the user, never a centre. An edge reads one of
/// the two settings, never both (D59-C): a hem without "Arriccia" the fan of its line, which
/// hides a ratio of the edge; a hem with "Arriccia", and any edge that is not a hem, its
/// ratio, and a fan of its line is ignored. The setting ignored stays, as an orphan.
///
/// A spread and a gathering name an edge of a line of the user, never a centre (a fold stays
/// straight, D51). Whether the edge can be opened, and whether it is free (only a free edge
/// is gathered: the others are sewn to their mate), is derived: a setting on an edge that
/// cannot take it stays, unused, like an orphan.
///
/// The centres ([`CurveId::CENTRE_FRONT`], [`CurveId::CENTRE_BACK`]) are lines like the
/// others here: an allowance can name them (the margin of a centre seam or opening), a
/// centre kind names nothing else. They exist while the mirror is on ([`Document::symmetry`](
/// crate::Document::symmetry)); their settings stay, dormant, while it is off.
///
/// The closures ([`Closures`], M8-T08) name a line of the user or a centre; their rules are
/// in their own module. So are those of the waistbands, the facings, the collars, the cuffs and the elastics ([`Bands`], M8-T14), which name a line
/// of the user, and those of the one flounce of the garment ([`Flounces`], M8).
///
/// Settings refer to pieces and lines by id and outlive them: when a piece or a line goes
/// away its settings stay, orphaned and ignored, and an undo that brings it back finds them
/// (D39). Ids are never reused (the engine allocates new ids above the largest one these
/// settings name, too), so an orphan never attaches to something else. An edit can only set
/// the edge of a piece and a line that exist.
///
/// Layout: structures of arrays, the allowances, centre kinds, spreads and gathered edges
/// sorted by key, the drops and the fans by line. Invariants, checked by [`Edges::check_invariants`] and
/// enforced by every edit and by deserialization: keys strictly increasing, piece ids at most
/// `MAX`, line ids at most `MAX` or a centre (a drop, a spread, a gathering, a fan: at most
/// `MAX`; a centre kind: a centre), values valid and canonical ([`validate_allowance`],
/// [`validate_drop`], [`validate_spread`], [`validate_fan`]) and never the default (a centre kind: never the
/// fold on the centre front; a spread: never 1).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(try_from = "EdgesRepr")]
pub struct Edges {
    allowance_keys: Vec<EdgeKey>,
    allowance_mm: Vec<f64>,
    drop_curves: Vec<CurveId>,
    drop_mm: Vec<f64>,
    centre_keys: Vec<EdgeKey>,
    centre_kinds: Vec<CentreKind>,
    spread_keys: Vec<EdgeKey>,
    spread_ratios: Vec<f64>,
    gathered: Vec<EdgeKey>,
    fan_curves: Vec<CurveId>,
    fan_deg: Vec<f64>,
    closures: Closures,
    bands: Bands,
    flounces: Flounces,
}

impl Edges {
    /// `true` if every edge has the default settings: the JSON of a document leaves it out.
    pub fn is_empty(&self) -> bool {
        self.allowance_keys.is_empty()
            && self.drop_curves.is_empty()
            && self.centre_keys.is_empty()
            && self.spread_keys.is_empty()
            && self.gathered.is_empty()
            && self.fan_curves.is_empty()
            && self.closures.is_empty()
            && self.bands.is_empty()
            && self.flounces.is_empty()
    }

    /// The seam allowance of `edge`, mm: its setting or [`DEFAULT_ALLOWANCE_MM`].
    pub fn allowance(&self, edge: EdgeKey) -> f64 {
        self.allowance_setting(edge).unwrap_or(DEFAULT_ALLOWANCE_MM)
    }

    /// The setting of the seam allowance of `edge`, if it has one.
    pub fn allowance_setting(&self, edge: EdgeKey) -> Option<f64> {
        let i = self.allowance_keys.binary_search(&edge).ok()?;
        Some(self.allowance_mm[i])
    }

    /// The hem drop of the free edges along `curve`, mm; 0 without one.
    pub fn drop(&self, curve: CurveId) -> f64 {
        self.drop_curves
            .binary_search(&curve)
            .map_or(0.0, |i| self.drop_mm[i])
    }

    /// The setting of the kind of the centre edge `edge`, if it has one (D49). Without one the
    /// edge is [`CentreKind::default_for`] its centre; [`Edges::centre_kind`] says which.
    pub fn centre(&self, edge: EdgeKey) -> Option<CentreKind> {
        let i = self.centre_keys.binary_search(&edge).ok()?;
        Some(self.centre_kinds[i])
    }

    /// The kind of the centre edge `edge`: its setting or the default, given whether the piece
    /// touches both centres (derived: the cut knows it).
    pub fn centre_kind(&self, edge: EdgeKey, touches_both: bool) -> CentreKind {
        self.centre(edge)
            .unwrap_or(CentreKind::default_for(edge.curve, touches_both))
    }

    /// The spread ratio of `edge` (D51): how many times its length the edge is opened to, in
    /// `[1, MAX_SPREAD]`; 1 without a setting.
    pub fn spread(&self, edge: EdgeKey) -> f64 {
        self.spread_keys
            .binary_search(&edge)
            .map_or(1.0, |i| self.spread_ratios[i])
    }

    /// Whether `edge` is gathered (D51, "Arriccia"): a free edge taken back to its length on
    /// the body. `false` without a setting (left flared).
    pub fn gathered(&self, edge: EdgeKey) -> bool {
        self.gathered.binary_search(&edge).is_ok()
    }

    /// Every spread setting, by increasing key.
    pub fn spreads(&self) -> impl ExactSizeIterator<Item = (EdgeKey, f64)> + '_ {
        self.spread_keys
            .iter()
            .copied()
            .zip(self.spread_ratios.iter().copied())
    }

    /// The fan of the opened hem along `curve`, degrees in `(0, MAX_FAN_DEG]` (D59); `None`
    /// for a closed hem.
    pub fn fan(&self, curve: CurveId) -> Option<f64> {
        let i = self.fan_curves.binary_search(&curve).ok()?;
        Some(self.fan_deg[i])
    }

    /// Every fan setting, by increasing line.
    pub fn fans(&self) -> impl ExactSizeIterator<Item = (CurveId, f64)> + '_ {
        self.fan_curves
            .iter()
            .copied()
            .zip(self.fan_deg.iter().copied())
    }

    /// The closures of the lines (M8-T08), orphans included.
    pub fn closures(&self) -> &Closures {
        &self.closures
    }

    /// The waistbands (M8-T14), the facings (M8), the collars, the cuffs (M10) and the elastics (M11) of the lines,
    /// orphans included.
    pub fn bands(&self) -> &Bands {
        &self.bands
    }

    /// The flounce (M8), orphaned or not.
    pub fn flounces(&self) -> &Flounces {
        &self.flounces
    }

    /// Every gathered edge, by increasing key.
    pub fn gathered_edges(&self) -> &[EdgeKey] {
        &self.gathered
    }

    /// Every centre setting, by increasing key.
    pub fn centres(&self) -> impl ExactSizeIterator<Item = (EdgeKey, CentreKind)> + '_ {
        self.centre_keys
            .iter()
            .copied()
            .zip(self.centre_kinds.iter().copied())
    }

    /// Every allowance setting, by increasing key.
    pub fn allowances(&self) -> impl ExactSizeIterator<Item = (EdgeKey, f64)> + '_ {
        self.allowance_keys
            .iter()
            .copied()
            .zip(self.allowance_mm.iter().copied())
    }

    /// Every drop setting, by increasing line.
    pub fn drops(&self) -> impl ExactSizeIterator<Item = (CurveId, f64)> + '_ {
        self.drop_curves
            .iter()
            .copied()
            .zip(self.drop_mm.iter().copied())
    }

    /// Largest piece id a setting names: new pieces are numbered above it.
    pub fn max_piece_id(&self) -> Option<PieceId> {
        let centres = self.centre_keys.iter().map(|k| k.piece);
        let spreads = self.spread_keys.iter().map(|k| k.piece);
        let gathered = self.gathered.iter().map(|k| k.piece);
        self.allowance_keys
            .iter()
            .map(|k| k.piece)
            .chain(centres)
            .chain(spreads)
            .chain(gathered)
            .max()
    }

    /// Largest id of a line of the user a setting names: new lines are numbered above it.
    /// The centres are not lines of the user and are left out (they are never handed out).
    pub fn max_curve_id(&self) -> Option<CurveId> {
        let allowances = self.allowance_keys.iter().map(|k| k.curve);
        let spreads = self.spread_keys.iter().map(|k| k.curve);
        let gathered = self.gathered.iter().map(|k| k.curve);
        let closures = self.closures.curves().iter().copied();
        let slits = self.closures.slits().map(|(curve, _)| curve);
        let pockets = self.closures.pockets().map(|(curve, _)| curve);
        let flounce = self.flounces.one().map(|r| r.on);
        allowances
            .chain(closures)
            .chain(slits)
            .chain(pockets)
            .chain(flounce)
            .filter(|c| !c.is_centre())
            .chain(spreads)
            .chain(gathered)
            .chain(self.drop_curves.last().copied())
            .chain(self.fan_curves.last().copied())
            .chain(self.bands.last_curve())
            .max()
    }

    /// Checks every invariant listed in the type documentation.
    ///
    /// # Errors
    /// The first broken invariant: allowances first, then drops, centres, spreads, gathered,
    /// fans, closures, bands, the flounce.
    pub fn check_invariants(&self) -> Result<(), EdgesError> {
        if self.allowance_mm.len() != self.allowance_keys.len()
            || self.drop_mm.len() != self.drop_curves.len()
            || self.centre_kinds.len() != self.centre_keys.len()
            || self.spread_ratios.len() != self.spread_keys.len()
            || self.fan_deg.len() != self.fan_curves.len()
        {
            return Err(EdgesError::Layout);
        }
        for (i, (key, mm)) in self.allowances().enumerate() {
            let (piece, curve) = (key.piece.0, key.curve.0);
            if i > 0 && self.allowance_keys[i - 1] >= key {
                return Err(EdgesError::AllowanceOrder { piece, curve });
            }
            let fail = |error| EdgesError::Allowance {
                piece,
                curve,
                error,
            };
            if key.piece > PieceId::MAX || (key.curve > CurveId::MAX && !key.curve.is_centre()) {
                return Err(fail(EditError::OutOfRange));
            }
            let canonical = validate_allowance(mm).map_err(fail)?;
            if canonical.to_bits() != mm.to_bits() || mm == DEFAULT_ALLOWANCE_MM {
                return Err(fail(EditError::OutOfRange));
            }
        }
        for (i, (curve, mm)) in self.drops().enumerate() {
            if i > 0 && self.drop_curves[i - 1] >= curve {
                return Err(EdgesError::DropOrder { curve: curve.0 });
            }
            let fail = |error| EdgesError::Drop {
                curve: curve.0,
                error,
            };
            if curve > CurveId::MAX {
                return Err(fail(EditError::OutOfRange));
            }
            let canonical = validate_drop(mm).map_err(fail)?;
            if canonical.to_bits() != mm.to_bits() || mm == 0.0 {
                return Err(fail(EditError::OutOfRange));
            }
        }
        for (i, (key, kind)) in self.centres().enumerate() {
            let (piece, curve) = (key.piece.0, key.curve.0);
            if i > 0 && self.centre_keys[i - 1] >= key {
                return Err(EdgesError::CentreOrder { piece, curve });
            }
            if key.piece > PieceId::MAX
                || !key.curve.is_centre()
                || stored_centre(key, kind).is_none()
                || kind.validated().is_err()
            {
                return Err(EdgesError::Centre {
                    piece,
                    curve,
                    error: EditError::OutOfRange,
                });
            }
        }
        for (i, (key, ratio)) in self.spreads().enumerate() {
            let (piece, curve) = (key.piece.0, key.curve.0);
            if i > 0 && self.spread_keys[i - 1] >= key {
                return Err(EdgesError::SpreadOrder { piece, curve });
            }
            let fail = |error| EdgesError::Spread {
                piece,
                curve,
                error,
            };
            if key.piece > PieceId::MAX || key.curve > CurveId::MAX {
                return Err(fail(EditError::OutOfRange));
            }
            validate_spread(ratio).map_err(fail)?;
            if is_closed(ratio) {
                return Err(fail(EditError::OutOfRange));
            }
        }
        for (i, &key) in self.gathered.iter().enumerate() {
            let (piece, curve) = (key.piece.0, key.curve.0);
            if i > 0 && self.gathered[i - 1] >= key {
                return Err(EdgesError::GatheredOrder { piece, curve });
            }
            if key.piece > PieceId::MAX || key.curve > CurveId::MAX {
                return Err(EdgesError::Gathered {
                    piece,
                    curve,
                    error: EditError::OutOfRange,
                });
            }
        }
        self.check_fans()?;
        self.closures.check_invariants()?;
        self.bands.check_invariants()?;
        Ok(self.flounces.check_invariants()?)
    }

    /// The fans of [`Edges::check_invariants`]: by strictly increasing line of the user, valid.
    fn check_fans(&self) -> Result<(), EdgesError> {
        for (i, (curve, deg)) in self.fans().enumerate() {
            if i > 0 && self.fan_curves[i - 1] >= curve {
                return Err(EdgesError::FanOrder { curve: curve.0 });
            }
            let fail = |error| EdgesError::Fan {
                curve: curve.0,
                error,
            };
            if curve > CurveId::MAX {
                return Err(fail(EditError::OutOfRange));
            }
            validate_fan(deg).map_err(fail)?;
        }
        Ok(())
    }

    // Edits: the value is checked here, the ids against the pieces and the lines by the
    // document. Each returns the inverse, or `None` if it has no effect.

    /// Sets the allowance of `edge`; `None` or the default removes the setting.
    pub(crate) fn set_allowance(
        &mut self,
        edge: EdgeKey,
        mm: Option<f64>,
    ) -> Result<Option<Edit>, EditError> {
        let mm = mm.map(validate_allowance).transpose()?;
        let mm = mm.filter(|&mm| mm != DEFAULT_ALLOWANCE_MM);
        let old = set_sorted(&mut self.allowance_keys, &mut self.allowance_mm, edge, mm);
        Ok(changed(old, mm).then_some(Edit::SetEdgeAllowance { edge, mm: old }))
    }

    /// Sets the kind of the centre edge `edge`, a centre the document has checked; `None` or
    /// the fold on the centre front removes the setting.
    pub(crate) fn set_centre(&mut self, edge: EdgeKey, kind: Option<CentreKind>) -> Option<Edit> {
        debug_assert!(edge.curve.is_centre());
        let new = kind.and_then(|kind| stored_centre(edge, kind));
        let old = match (self.centre_keys.binary_search(&edge), new) {
            (Ok(i), Some(kind)) => Some(std::mem::replace(&mut self.centre_kinds[i], kind)),
            (Ok(i), None) => {
                self.centre_keys.remove(i);
                Some(self.centre_kinds.remove(i))
            }
            (Err(i), Some(kind)) => {
                self.centre_keys.insert(i, edge);
                self.centre_kinds.insert(i, kind);
                None
            }
            (Err(_), None) => None,
        };
        (old != new).then_some(Edit::SetEdgeCentre { edge, kind: old })
    }

    /// Sets the spread ratio of `edge`; `None` or 1 removes the setting. The inverse carries
    /// the old ratio, `Some(1.0)` when there was none: a drag of the handles sends values
    /// (`Some`), and one back to ×1 then ends equal to its inverse and leaves no undo step.
    pub(crate) fn set_spread(
        &mut self,
        edge: EdgeKey,
        ratio: Option<f64>,
    ) -> Result<Option<Edit>, EditError> {
        let ratio = ratio.map(validate_spread).transpose()?;
        let ratio = ratio.filter(|&r| !is_closed(r));
        let old = set_sorted(&mut self.spread_keys, &mut self.spread_ratios, edge, ratio);
        Ok(changed(old, ratio).then_some(Edit::SetEdgeSpread {
            edge,
            ratio: Some(old.unwrap_or(1.0)),
        }))
    }

    /// Gathers `edge` or leaves it flared.
    pub(crate) fn set_gathered(&mut self, edge: EdgeKey, on: bool) -> Option<Edit> {
        match (self.gathered.binary_search(&edge), on) {
            (Ok(i), false) => {
                self.gathered.remove(i);
            }
            (Err(i), true) => self.gathered.insert(i, edge),
            (Ok(_), true) | (Err(_), false) => return None,
        }
        Some(Edit::SetEdgeGathered { edge, on: !on })
    }

    /// Sets the fan of the hem along `curve`, a line the document has checked; `None` closes
    /// it. The inverse carries the old fan, `None` when there was none: a drag that snaps back
    /// to closed sends `None` and ends equal to its inverse (no undo step).
    pub(crate) fn set_fan(
        &mut self,
        curve: CurveId,
        deg: Option<f64>,
    ) -> Result<Option<Edit>, EditError> {
        let deg = deg.map(validate_fan).transpose()?;
        let old = set_sorted(&mut self.fan_curves, &mut self.fan_deg, curve, deg);
        Ok(changed(old, deg).then_some(Edit::SetHemFan { curve, deg: old }))
    }

    /// Sets the closure of `curve`, both checked by the document; `None` takes it away.
    pub(crate) fn set_closure(&mut self, curve: CurveId, closure: Option<Closure>) -> Option<Edit> {
        let old = self.closures.set(curve, closure);
        (old != closure).then_some(Edit::SetClosure {
            curve,
            closure: old,
        })
    }

    /// Sets the slit of `curve`, both checked by the document; `None` takes it away.
    pub(crate) fn set_slit(&mut self, curve: CurveId, slit: Option<Slit>) -> Option<Edit> {
        let old = self.closures.set_slit(curve, slit);
        (old != slit).then_some(Edit::SetSlit { curve, slit: old })
    }

    /// Sets the pocket of `curve`, both checked by the document; `None` takes it away.
    pub(crate) fn set_pocket(&mut self, curve: CurveId, pocket: Option<Pocket>) -> Option<Edit> {
        let old = self.closures.set_pocket(curve, pocket);
        (old != pocket).then_some(Edit::SetPocket { curve, pocket: old })
    }

    /// Sets the waistband of `curve`, both checked by the document; `None` takes it away.
    pub(crate) fn set_band(&mut self, curve: CurveId, mm: Option<f64>) -> Option<Edit> {
        let old = self.bands.set(curve, mm);
        changed(old, mm).then_some(Edit::SetBand { curve, mm: old })
    }

    /// Sets the facing of `curve`, both checked by the document; `None` takes it away.
    pub(crate) fn set_facing(&mut self, curve: CurveId, mm: Option<f64>) -> Option<Edit> {
        let old = self.bands.set_facing(curve, mm);
        changed(old, mm).then_some(Edit::SetFacing { curve, mm: old })
    }

    /// Sets the collar of `curve`, both checked by the document; `None` takes it away.
    pub(crate) fn set_collar(&mut self, curve: CurveId, mm: Option<f64>) -> Option<Edit> {
        let old = self.bands.set_collar(curve, mm);
        changed(old, mm).then_some(Edit::SetCollar { curve, mm: old })
    }

    /// Sets the cuff of `curve`, both checked by the document; `None` takes it away.
    pub(crate) fn set_cuff(&mut self, curve: CurveId, mm: Option<f64>) -> Option<Edit> {
        let old = self.bands.set_cuff(curve, mm);
        changed(old, mm).then_some(Edit::SetCuff { curve, mm: old })
    }

    /// Sets the elastic of `curve`, both checked by the document; `None` takes it away.
    pub(crate) fn set_elastic(&mut self, curve: CurveId, mm: Option<f64>) -> Option<Edit> {
        let old = self.bands.set_elastic(curve, mm);
        changed(old, mm).then_some(Edit::SetElastic { curve, mm: old })
    }

    /// Makes `flounce` on `curve`, both checked by the document, the one flounce of the garment,
    /// or takes away the one there is, whatever its line. The inverse names the line of the old
    /// one.
    pub(crate) fn set_flounce(
        &mut self,
        curve: CurveId,
        flounce: Option<FlounceSpec>,
    ) -> Option<Edit> {
        let new = flounce.map(|spec| Flounce { on: curve, spec });
        let old = self.flounces.replace(new);
        (old != new).then_some(Edit::SetFlounce {
            curve: old.map_or(curve, |r| r.on),
            flounce: old.map(|r| r.spec),
        })
    }

    /// Sets the drop of `curve`; 0 removes the setting.
    pub(crate) fn set_drop(&mut self, curve: CurveId, mm: f64) -> Result<Option<Edit>, EditError> {
        let mm = validate_drop(mm)?;
        let new = (mm != 0.0).then_some(mm);
        let old = set_sorted(&mut self.drop_curves, &mut self.drop_mm, curve, new);
        Ok(changed(old, new).then(|| Edit::SetCurveDrop {
            curve,
            mm: old.unwrap_or(0.0),
        }))
    }
}

/// `true` for the ratio of an edge not opened, the default: 1, to the bit (a valid ratio is
/// never `-0.0` or NaN, so the bits say the same as `==`).
fn is_closed(ratio: f64) -> bool {
    ratio.to_bits() == 1.0_f64.to_bits()
}

/// The setting stored for `kind` on the centre edge `edge`: none for the fold on the centre
/// front, which is the default whatever the cut (D49).
fn stored_centre(edge: EdgeKey, kind: CentreKind) -> Option<CentreKind> {
    (edge.curve != CurveId::CENTRE_FRONT || kind != CentreKind::Fold).then_some(kind)
}

/// Puts `value` under `key` in the sorted parallel arrays (`None` removes it) and returns
/// the value that was there.
fn set_sorted<K: Ord>(
    keys: &mut Vec<K>,
    values: &mut Vec<f64>,
    key: K,
    value: Option<f64>,
) -> Option<f64> {
    match (keys.binary_search(&key), value) {
        (Ok(i), Some(v)) => Some(std::mem::replace(&mut values[i], v)),
        (Ok(i), None) => {
            keys.remove(i);
            Some(values.remove(i))
        }
        (Err(i), Some(v)) => {
            keys.insert(i, key);
            values.insert(i, v);
            None
        }
        (Err(_), None) => None,
    }
}

/// `true` if the setting changes, bit for bit.
fn changed(old: Option<f64>, new: Option<f64>) -> bool {
    old.map(f64::to_bits) != new.map(f64::to_bits)
}

// JSON (D8): `{"allowances":[{"piece":1,"curve":3,"mm":15.0}],"drops":[{"curve":3,"mm":400.0}],
// "centres":[{"piece":1,"curve":4294967294,"kind":"seam"},
//            {"piece":2,"curve":4294967293,"kind":"buttons","mm":12}],
// "spreads":[{"piece":1,"curve":3,"ratio":1.5}],"gathered":[{"piece":1,"curve":3}],
// "fans":[{"curve":3,"deg":90.0}],"closures":[..],"bands":[..],"flounces":[..]}`
// (the last three in `closures.rs`, `bands.rs` and `flounces.rs`), each list left out when empty, the whole
// object left out when all are (the documents written before M2-T24, M3-T11, M3-T23 and D59
// keep their bytes). A setting equal to the default is read as none; `-0.0` as `0.0`.

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EdgesRepr {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    allowances: Vec<AllowanceRepr>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    drops: Vec<DropRepr>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    centres: Vec<CentreRepr>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    spreads: Vec<SpreadRepr>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    gathered: Vec<EdgeKey>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fans: Vec<FanRepr>,
    #[serde(default, skip_serializing_if = "Closures::is_empty")]
    closures: Closures,
    #[serde(default, skip_serializing_if = "Bands::is_empty")]
    bands: Bands,
    /// The versions before it refuse a file with one: a field they do not know.
    #[serde(default, skip_serializing_if = "Flounces::is_empty")]
    flounces: Flounces,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AllowanceRepr {
    piece: PieceId,
    curve: CurveId,
    mm: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DropRepr {
    curve: CurveId,
    mm: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CentreRepr {
    piece: PieceId,
    curve: CurveId,
    kind: CentreName,
    /// The diameter of the buttons: of a buttoned centre, which has it always, and of no other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mm: Option<u8>,
}

/// [`CentreKind`] in the file, its button beside it. A version without buttons does not know the
/// name and refuses the file.
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum CentreName {
    Fold,
    Seam,
    Open,
    Buttons,
}

impl CentreRepr {
    fn new(key: EdgeKey, kind: CentreKind) -> Self {
        Self {
            piece: key.piece,
            curve: key.curve,
            kind: match kind {
                CentreKind::Fold => CentreName::Fold,
                CentreKind::Seam => CentreName::Seam,
                CentreKind::Open => CentreName::Open,
                CentreKind::Buttons { .. } => CentreName::Buttons,
            },
            mm: kind.button_mm(),
        }
    }

    fn kind(&self) -> Result<CentreKind, EdgesError> {
        let kind = match (self.kind, self.mm) {
            (CentreName::Fold, None) => Ok(CentreKind::Fold),
            (CentreName::Seam, None) => Ok(CentreKind::Seam),
            (CentreName::Open, None) => Ok(CentreKind::Open),
            (CentreName::Buttons, Some(mm)) => CentreKind::Buttons { mm }.validated(),
            _ => Err(EditError::OutOfRange),
        };
        kind.map_err(|error| EdgesError::Centre {
            piece: self.piece.0,
            curve: self.curve.0,
            error,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SpreadRepr {
    piece: PieceId,
    curve: CurveId,
    ratio: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FanRepr {
    curve: CurveId,
    deg: f64,
}

impl TryFrom<EdgesRepr> for Edges {
    type Error = EdgesError;

    fn try_from(repr: EdgesRepr) -> Result<Self, EdgesError> {
        let mut edges = Self::default();
        for a in repr.allowances {
            let key = EdgeKey {
                piece: a.piece,
                curve: a.curve,
            };
            let mm = validate_allowance(a.mm).map_err(|error| EdgesError::Allowance {
                piece: a.piece.0,
                curve: a.curve.0,
                error,
            })?;
            if mm != DEFAULT_ALLOWANCE_MM {
                edges.allowance_keys.push(key);
                edges.allowance_mm.push(mm);
            }
        }
        for d in repr.drops {
            let mm = validate_drop(d.mm).map_err(|error| EdgesError::Drop {
                curve: d.curve.0,
                error,
            })?;
            if mm != 0.0 {
                edges.drop_curves.push(d.curve);
                edges.drop_mm.push(mm);
            }
        }
        for c in repr.centres {
            let key = EdgeKey {
                piece: c.piece,
                curve: c.curve,
            };
            // The order and the ids are checked below; the fold on the centre front is none.
            if let Some(kind) = stored_centre(key, c.kind()?) {
                edges.centre_keys.push(key);
                edges.centre_kinds.push(kind);
            }
        }
        for s in repr.spreads {
            let ratio = validate_spread(s.ratio).map_err(|error| EdgesError::Spread {
                piece: s.piece.0,
                curve: s.curve.0,
                error,
            })?;
            if !is_closed(ratio) {
                edges.spread_keys.push(EdgeKey {
                    piece: s.piece,
                    curve: s.curve,
                });
                edges.spread_ratios.push(ratio);
            }
        }
        edges.gathered = repr.gathered;
        for f in repr.fans {
            let deg = validate_fan(f.deg).map_err(|error| EdgesError::Fan {
                curve: f.curve.0,
                error,
            })?;
            edges.fan_curves.push(f.curve);
            edges.fan_deg.push(deg);
        }
        edges.closures = repr.closures;
        edges.bands = repr.bands;
        edges.flounces = repr.flounces;
        edges.check_invariants()?;
        Ok(edges)
    }
}

impl Serialize for Edges {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        EdgesRepr {
            allowances: self
                .allowances()
                .map(|(key, mm)| AllowanceRepr {
                    piece: key.piece,
                    curve: key.curve,
                    mm,
                })
                .collect(),
            drops: self
                .drops()
                .map(|(curve, mm)| DropRepr { curve, mm })
                .collect(),
            centres: self
                .centres()
                .map(|(key, kind)| CentreRepr::new(key, kind))
                .collect(),
            spreads: self
                .spreads()
                .map(|(key, ratio)| SpreadRepr {
                    piece: key.piece,
                    curve: key.curve,
                    ratio,
                })
                .collect(),
            gathered: self.gathered.clone(),
            fans: self
                .fans()
                .map(|(curve, deg)| FanRepr { curve, deg })
                .collect(),
            closures: self.closures.clone(),
            bands: self.bands.clone(),
            flounces: self.flounces,
        }
        .serialize(serializer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(face: u32) -> Anchor {
        Anchor {
            face,
            u: 0.25,
            v: 0.5,
        }
    }

    #[test]
    fn names() {
        for good in ["", "Davanti", "Manica sinistra", &"é".repeat(40), "a b"] {
            assert_eq!(check_piece_name(good), Ok(()), "{good:?}");
        }
        for bad in [
            &"x".repeat(41),
            &"é".repeat(41),
            "a\nb",
            "\t",
            "a\u{7f}",
            "\u{85}",
        ] {
            assert_eq!(
                check_piece_name(bad),
                Err(EditError::InvalidName),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn edits_keep_the_order_and_invert_exactly() {
        let mut pieces = Pieces::default();
        for id in [5, 1, 3] {
            pieces.add(PieceId(id), at(id), "").unwrap();
        }
        assert_eq!(pieces.ids(), &[PieceId(1), PieceId(3), PieceId(5)]);
        let before = pieces.clone();
        let rename = pieces.set_name(PieceId(3), "Dietro").unwrap().unwrap();
        assert_eq!(pieces.get(PieceId(3)).unwrap().name, "Dietro");
        assert_eq!(pieces.set_name(PieceId(3), "Dietro"), Ok(None));
        let Some(Edit::AddPiece { id, seed, name }) = pieces.remove(PieceId(3)).unwrap() else {
            panic!("not an AddPiece");
        };
        assert_eq!((id, seed, name.as_str()), (PieceId(3), at(3), "Dietro"));
        pieces.add(id, seed, &name).unwrap();
        let Edit::SetPieceName { id, name } = rename else {
            panic!("{rename:?}");
        };
        pieces.set_name(id, &name).unwrap();
        assert_eq!(pieces, before);
        assert_eq!(pieces.max_id(), Some(PieceId(5)));
    }

    #[test]
    fn invariant_violations_are_reported() {
        let mut pieces = Pieces::default();
        pieces.add(PieceId(1), at(0), "a").unwrap();
        pieces.add(PieceId(2), at(0), "b").unwrap();
        let mut bad = pieces.clone();
        bad.ids.swap(0, 1);
        assert_eq!(bad.check_invariants(), Err(PiecesError::Order { id: 1 }));
        let mut bad = pieces.clone();
        bad.seeds[1].v = -0.0;
        assert_eq!(
            bad.check_invariants(),
            Err(PiecesError::Piece {
                id: 2,
                error: EditError::InvalidAnchor
            })
        );
        let mut bad = pieces.clone();
        bad.names[0].push('\n');
        assert_eq!(
            bad.check_invariants(),
            Err(PiecesError::Piece {
                id: 1,
                error: EditError::InvalidName
            })
        );
        let mut bad = pieces.clone();
        bad.names.pop();
        assert_eq!(bad.check_invariants(), Err(PiecesError::Layout));
        let mut bad = pieces;
        bad.ids[1] = PieceId(u32::MAX);
        assert_eq!(
            bad.check_invariants(),
            Err(PiecesError::Piece {
                id: u32::MAX,
                error: EditError::OutOfRange
            })
        );
    }

    fn key(piece: u32, curve: u32) -> EdgeKey {
        EdgeKey {
            piece: PieceId(piece),
            curve: CurveId(curve),
        }
    }

    #[test]
    fn edge_settings_keep_the_order_and_report_violations() {
        let mut edges = Edges::default();
        for (p, c, mm) in [(2, 1, 5.0), (1, 9, 0.0), (1, 2, 50.0)] {
            assert!(edges.set_allowance(key(p, c), Some(mm)).unwrap().is_some());
        }
        edges.set_drop(CurveId(4), 400.0).unwrap();
        edges.set_drop(CurveId(1), 5.0).unwrap();
        assert_eq!(edges.check_invariants(), Ok(()));
        let keys: Vec<_> = edges.allowances().map(|(k, _)| k).collect();
        assert_eq!(keys, [key(1, 2), key(1, 9), key(2, 1)]);
        assert_eq!(edges.max_piece_id(), Some(PieceId(2)));
        assert_eq!(edges.max_curve_id(), Some(CurveId(9)));
        assert_eq!(edges.set_drop(CurveId(4), -0.5), Err(EditError::OutOfRange));
        assert_eq!(
            edges.set_allowance(key(1, 1), Some(f64::NAN)),
            Err(EditError::NotFinite)
        );

        let mut bad = edges.clone();
        bad.allowance_keys.swap(0, 1);
        assert_eq!(
            bad.check_invariants(),
            Err(EdgesError::AllowanceOrder { piece: 1, curve: 2 })
        );
        let mut bad = edges.clone();
        bad.allowance_mm[0] = DEFAULT_ALLOWANCE_MM;
        assert!(matches!(
            bad.check_invariants(),
            Err(EdgesError::Allowance {
                piece: 1,
                curve: 2,
                ..
            })
        ));
        let mut bad = edges.clone();
        bad.allowance_mm[1] = -0.0;
        assert!(bad.check_invariants().is_err(), "-0.0 is not canonical");
        let mut bad = edges.clone();
        bad.drop_mm[0] = 0.0;
        assert!(matches!(
            bad.check_invariants(),
            Err(EdgesError::Drop { curve: 1, .. })
        ));
        let mut bad = edges.clone();
        bad.drop_curves.swap(0, 1);
        assert_eq!(
            bad.check_invariants(),
            Err(EdgesError::DropOrder { curve: 1 })
        );
        let mut bad = edges;
        bad.drop_mm.pop();
        assert_eq!(bad.check_invariants(), Err(EdgesError::Layout));
    }

    #[test]
    fn centre_settings_keep_the_order_and_report_violations() {
        let front = CurveId::CENTRE_FRONT.0;
        let back = CurveId::CENTRE_BACK.0;
        let mut edges = Edges::default();
        assert_eq!(
            edges.set_centre(key(2, back), Some(CentreKind::Open)),
            Some(Edit::SetEdgeCentre {
                edge: key(2, back),
                kind: None
            })
        );
        assert_eq!(
            edges.set_centre(key(1, front), Some(CentreKind::Fold)),
            None
        );
        assert!(
            edges
                .set_centre(key(1, front), Some(CentreKind::Seam))
                .is_some()
        );
        assert!(
            edges
                .set_centre(key(1, back), Some(CentreKind::Fold))
                .is_some()
        );
        assert!(!edges.is_empty());
        assert_eq!(edges.check_invariants(), Ok(()));
        let keys: Vec<_> = edges.centres().map(|(k, _)| k).collect();
        assert_eq!(keys, [key(1, front), key(1, back), key(2, back)]);
        assert_eq!(edges.max_piece_id(), Some(PieceId(2)));
        assert_eq!(edges.max_curve_id(), None);
        assert_eq!(
            CentreKind::default_for(CurveId::CENTRE_BACK, true),
            CentreKind::Seam
        );
        assert_eq!(
            CentreKind::default_for(CurveId::CENTRE_BACK, false),
            CentreKind::Fold
        );
        assert_eq!(
            CentreKind::default_for(CurveId::CENTRE_FRONT, true),
            CentreKind::Fold
        );

        let mut bad = edges.clone();
        bad.centre_keys.swap(0, 1);
        assert_eq!(
            bad.check_invariants(),
            Err(EdgesError::CentreOrder {
                piece: 1,
                curve: front
            })
        );
        let mut bad = edges.clone();
        bad.centre_kinds[0] = CentreKind::Fold;
        assert!(
            matches!(
                bad.check_invariants(),
                Err(EdgesError::Centre { piece: 1, .. })
            ),
            "the default"
        );
        let mut bad = edges.clone();
        bad.centre_keys[2] = key(2, 7);
        assert!(bad.check_invariants().is_err(), "not a centre");
        let mut bad = edges.clone();
        bad.centre_kinds.pop();
        assert_eq!(bad.check_invariants(), Err(EdgesError::Layout));
        // Margins may name a centre, drops may not.
        let mut margins = Edges::default();
        margins.set_allowance(key(1, back), Some(20.0)).unwrap();
        assert_eq!(margins.check_invariants(), Ok(()));
        assert_eq!(margins.max_curve_id(), None);
        let mut bad = margins.clone();
        bad.allowance_keys[0] = key(1, u32::MAX);
        assert!(bad.check_invariants().is_err());
        let mut bad = margins;
        bad.drop_curves.push(CurveId::CENTRE_BACK);
        bad.drop_mm.push(5.0);
        assert!(bad.check_invariants().is_err());
    }

    #[test]
    fn mirrored_pieces() {
        let mut m = Mirrored::default();
        assert_eq!(m.set(PieceId(3), Copies::One), None);
        assert_eq!(
            m.set(PieceId(3), Copies::MirroredPair),
            Some(Edit::SetPieceCopies {
                id: PieceId(3),
                copies: Copies::One
            })
        );
        m.set(PieceId(1), Copies::MirroredPair);
        assert_eq!(m.ids(), &[PieceId(1), PieceId(3)]);
        assert_eq!(m.set(PieceId(1), Copies::MirroredPair), None);
        assert_eq!(
            m.set(PieceId(1), Copies::One),
            Some(Edit::SetPieceCopies {
                id: PieceId(1),
                copies: Copies::MirroredPair
            })
        );
        assert_eq!(serde_json::to_string(&m).unwrap(), "[3]");
        assert_eq!(
            serde_json::to_string(&Copies::MirroredPair).unwrap(),
            "\"mirroredPair\""
        );
    }

    #[test]
    fn colors() {
        assert_eq!(PieceId(0).color(), PIECE_PALETTE[0]);
        assert_eq!(PieceId(12).color(), PIECE_PALETTE[2]);
        assert_eq!(
            PieceId::MAX.color(),
            PIECE_PALETTE[(u32::MAX - 1) as usize % 10]
        );
        for w in PIECE_PALETTE.windows(2) {
            assert_ne!(w[0], w[1]);
        }
        let [r, g, b] = PieceId(0).color_linear();
        assert!((r - 0.0423).abs() < 1e-3, "{r}");
        assert!((g - 0.1987).abs() < 1e-3, "{g}");
        assert!((b - 0.6654).abs() < 1e-3, "{b}");
        assert!(PIECE_PALETTE.iter().all(|&c| c <= 0x00ff_ffff));
    }
}
