//! Transient events delivered once to the UI with the next update.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::command::Paper;
use crate::edit::EditError;
use crate::file::FileError;
use crate::update::{NotPrintable, PrintWarning, SizesRefusal};

/// Why a command was rejected. A key: the UI turns it into text (D8).
///
/// Crosses the bridge as a camelCase string (`"nothingToUndo"`), like [`Measurement`](crate::Measurement).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum RejectReason {
    /// The command JSON could not be parsed, or the command is not one the UI may send (a
    /// line edit other than `setCurveKind` in [`Command::Edit`](crate::Command::Edit)).
    Malformed,
    OutOfRange,
    NotFinite,
    NothingToUndo,
    NothingToRedo,
    /// A node, curve or piece that does not exist (any more).
    UnknownId,
    /// The id of a new node, curve or piece is taken, or a node to remove is still used by a
    /// curve.
    IdInUse,
    /// The change would break the rules of a curve (a node twice, a closed curve with fewer
    /// than three nodes).
    InvalidCurve,
    /// A point outside its triangle.
    InvalidAnchor,
    /// The gesture needs a point on the body and the pointer is not on it.
    OffBody,
    /// A piece name longer than 40 characters or with control characters.
    InvalidName,
    /// A tap of the piece tool on a region that holds the head, a hand or a foot: it cannot
    /// become a piece (D33).
    NotWearable,
    /// `loadDocument` or `openExample` with a file that does not open: the event says why
    /// (`document`).
    InvalidDocument,
    /// `exportPdf` while something stops the print: the event says what (`print`).
    NotPrintable,
    /// `setSymmetry` on while a node, a line or a piece is on the right half of the body, or a
    /// line crosses the centre (D48): the mirror would draw over them. Nothing changes.
    RightSide,
    /// `traceReference` on a reference that already has a line along it (the middle line
    /// included, with the mirror on): two lines one over the other cut nothing. Nothing
    /// changes.
    OverlapsLine,
    /// `exportPdf` with `sizes` (M5-T09) that cannot be printed: the event says which size
    /// and why (`sizes`). Nothing is written.
    SizesNotPrintable,
    /// `setFlounce` on a line while another has the flounce of the garment. Nothing changes.
    OneFlounce,
    /// `setFly` on a centre front without a zip where no fly can be: it does not go straight down
    /// from the waist, has no room beside it, or opens by less than 100 mm or more than 200.
    /// Nothing changes: a plain zip is `setZip`.
    NoFly,
}

impl From<EditError> for RejectReason {
    fn from(err: EditError) -> Self {
        match err {
            EditError::OutOfRange => Self::OutOfRange,
            EditError::NotFinite => Self::NotFinite,
            EditError::UnknownId => Self::UnknownId,
            EditError::IdInUse => Self::IdInUse,
            EditError::InvalidCurve => Self::InvalidCurve,
            EditError::InvalidAnchor => Self::InvalidAnchor,
            EditError::InvalidName => Self::InvalidName,
        }
    }
}

/// Something the UI should know about once (a toast, a log line), as opposed to state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Event {
    /// A command had no effect because it was invalid. `detail` is for developers (logs), not
    /// for the user.
    CommandRejected {
        reason: RejectReason,
        detail: String,
        /// For `notPrintable`: what stops the print, and which piece. Absent otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        print: Option<NotPrintable>,
        /// For `invalidDocument`: why the file does not open. Absent otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        document: Option<DocumentRefusal>,
        /// For `sizesNotPrintable`: which size, and why. Absent otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        sizes: Option<SizesRefusal>,
    },
    /// Document and undo history had diverged; the document was rebuilt from a checkpoint.
    HistoryRepaired {},
    /// The document `loadDocument` just opened has a hem let down over a wider body, and it is cut wide
    /// enough to go round it: wider than versions before did, which the file does not say (D220). Once
    /// for each opening, when its table is ready; the UI says it once for good.
    HemsWidened {},
    /// The PDF asked by `exportPdf` is ready: `MouApp.takeExport()` gives its `bytes`
    /// (once). `pages` is the number of pages of the file: the cover and one per sheet
    /// printed. `paper` is that of the command; `size` the size of the body written on the
    /// cover, `null` for "Su misura": with the title the UI passed, what names the file.
    /// `warnings` is what is open on the table that did not stop the print (M2 review M3),
    /// as `PagesView.warnings`: the UI says it in place of "ready".
    ///
    /// For a print of several sizes nested (`exportPdf` with `sizes`, M5-T09): `sizes` are
    /// the sizes printed, from the smallest, `size` is `null` and `warnings` has only notes
    /// (`snug`, `loose`) of any of them, by size; `sizes` is absent for the print of one size.
    ExportReady {
        bytes: u32,
        pages: u32,
        paper: Paper,
        size: Option<u32>,
        warnings: Vec<PrintWarning>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(optional, as = "Option<Vec<u32>>")]
        sizes: Vec<u32>,
    },
    /// The project file asked by `saveDocument` is ready: `MouApp.takeDocument()` gives it
    /// (once), `bytes` long in UTF-8. The document as it was at that point of the queue.
    DocumentReady { bytes: u32 },
}

/// Why a file given to `loadDocument` (or `openExample`) does not open (D47). A key with its
/// data: the UI turns it into words (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum DocumentRefusal {
    /// Not a project of this program: not JSON, or JSON of something else.
    NotAProject {},
    /// A project made with a newer version, of a later `schema`.
    Newer { schema: u32 },
    /// A project made on another mannequin.
    OtherBody {},
    /// A project of this version that is damaged: a part missing or out of its rules, a
    /// point off the body.
    Invalid {},
    /// A project with many more lines than a garment has: opening it would stop everything.
    TooLarge {},
}

impl From<&FileError> for DocumentRefusal {
    fn from(err: &FileError) -> Self {
        match *err {
            FileError::NotJson(_) | FileError::NotAProject => Self::NotAProject {},
            FileError::Newer { schema } => Self::Newer { schema },
            FileError::OtherBody => Self::OtherBody {},
            FileError::Invalid(_) => Self::Invalid {},
            FileError::TooLarge { .. } => Self::TooLarge {},
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_shape() {
        let rejected = Event::CommandRejected {
            reason: RejectReason::NothingToUndo,
            detail: String::new(),
            print: None,
            document: None,
            sizes: None,
        };
        let json = serde_json::to_string(&rejected).unwrap();
        assert_eq!(
            json,
            r#"{"type":"commandRejected","reason":"nothingToUndo","detail":""}"#
        );
        assert_eq!(serde_json::from_str::<Event>(&json).unwrap(), rejected);
        assert_eq!(
            serde_json::to_string(&Event::HistoryRepaired {}).unwrap(),
            r#"{"type":"historyRepaired"}"#
        );
        let blocked = Event::CommandRejected {
            reason: RejectReason::NotPrintable,
            detail: String::new(),
            print: Some(NotPrintable::Flipped {
                piece: crate::PieceId(3),
            }),
            document: None,
            sizes: None,
        };
        let json = serde_json::to_string(&blocked).unwrap();
        assert_eq!(
            json,
            r#"{"type":"commandRejected","reason":"notPrintable","detail":"","print":{"type":"flipped","piece":3}}"#
        );
        assert_eq!(serde_json::from_str::<Event>(&json).unwrap(), blocked);
        let ready = Event::ExportReady {
            bytes: 29_000,
            pages: 7,
            paper: Paper::A4,
            size: Some(44),
            warnings: vec![
                PrintWarning::Tight {
                    piece: crate::PieceId(0),
                    pct: 18.5,
                },
                PrintWarning::SeamOff {
                    label: 5,
                    pieces: [crate::PieceId(0), crate::PieceId(1)],
                    diff_mm: -1.25,
                },
            ],
            sizes: Vec::new(),
        };
        let json = serde_json::to_string(&ready).unwrap();
        assert_eq!(
            json,
            r#"{"type":"exportReady","bytes":29000,"pages":7,"paper":"a4","size":44,"warnings":[{"type":"tight","piece":0,"pct":18.5},{"type":"seamOff","label":5,"pieces":[0,1],"diffMm":-1.25}]}"#
        );
        assert_eq!(serde_json::from_str::<Event>(&json).unwrap(), ready);
        let refused = Event::CommandRejected {
            reason: RejectReason::InvalidDocument,
            detail: String::new(),
            print: None,
            document: Some(DocumentRefusal::Newer { schema: 2 }),
            sizes: None,
        };
        let json = serde_json::to_string(&refused).unwrap();
        assert_eq!(
            json,
            r#"{"type":"commandRejected","reason":"invalidDocument","detail":"","document":{"type":"newer","schema":2}}"#
        );
        assert_eq!(serde_json::from_str::<Event>(&json).unwrap(), refused);
        let saved = Event::DocumentReady { bytes: 8_000 };
        let json = serde_json::to_string(&saved).unwrap();
        assert_eq!(json, r#"{"type":"documentReady","bytes":8000}"#);
        assert_eq!(serde_json::from_str::<Event>(&json).unwrap(), saved);
    }

    #[test]
    fn edit_errors_map_to_reasons() {
        for (err, reason, key) in [
            (
                EditError::OutOfRange,
                RejectReason::OutOfRange,
                "outOfRange",
            ),
            (EditError::NotFinite, RejectReason::NotFinite, "notFinite"),
            (EditError::UnknownId, RejectReason::UnknownId, "unknownId"),
            (EditError::IdInUse, RejectReason::IdInUse, "idInUse"),
            (
                EditError::InvalidCurve,
                RejectReason::InvalidCurve,
                "invalidCurve",
            ),
            (
                EditError::InvalidAnchor,
                RejectReason::InvalidAnchor,
                "invalidAnchor",
            ),
            (
                EditError::InvalidName,
                RejectReason::InvalidName,
                "invalidName",
            ),
        ] {
            assert_eq!(RejectReason::from(err), reason);
            assert_eq!(
                serde_json::to_string(&reason).unwrap(),
                format!("\"{key}\"")
            );
        }
        assert_eq!(
            serde_json::to_string(&RejectReason::OffBody).unwrap(),
            r#""offBody""#
        );
    }
}
