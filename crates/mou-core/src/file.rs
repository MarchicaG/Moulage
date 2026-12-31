//! The project file: the envelope around the saved document (D47).
//!
//! A project is saved as `name.mou.json`:
//!
//! ```json
//! {
//!   "format": "moulage-project",
//!   "schema": 1,
//!   "body": { "base": 1, "topology": "0123456789abcdef" },
//!   "document": { "avatar": { … }, "lines": { … }, … }
//! }
//! ```
//!
//! `document` is the JSON of [`Document`] as it is, the future `project.json` of the `.mou`
//! zip of M5 (whose `manifest.json` carries the same `format`, `schema` and `body`). Only
//! source data: everything derived is computed again on opening.
//!
//! - **`schema`** rises only for an incompatible change of the document. A field added with
//!   `serde(default)` and not written when it holds its default changes nothing. A file of a
//!   higher schema is refused whole ([`FileError::Newer`]), never read in part; one of a lower
//!   schema is brought to this one by `upgrade`, the one place where migrations go. A file has the
//!   lowest schema that can say what is in it, so that an older version opens all it can: 2 with an
//!   elastic (M11), which the readers of schema 1 take for a broken document, 1 without.
//! - **`body`** says which body the anchors are on: `base` is the id of the base body
//!   (`AvatarSpec::base`), `topology` the [`topology_hash`] of its asset as 16 lowercase hex
//!   digits (a `u64` does not fit a JSON number that JavaScript reads exactly). The hash is
//!   of the vertex count, the face count and the triangle indices, not of the shape or the
//!   measurements: it changes exactly when a face index of a saved point would mean another
//!   place, that is when the file was made on another mannequin ([`FileError::OtherBody`]).
//!
//! [`read_project`] also accepts a bare [`Document`] (the reference garments of
//! `tests/golden/` and the examples): it carries no stamp, and is taken to be on the base body
//! it names.
//!
//! [`topology_hash`]: mou_mesh::body::topology_hash

use std::fmt;

use mou_mesh::body::BodyAsset;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::doc::Document;

/// The `format` of a project file.
pub const FILE_FORMAT: &str = "moulage-project";
/// The highest schema this build reads, that of a document with an elastic.
pub const FILE_SCHEMA: u32 = 2;
/// The schema of every other document, which the versions of before the elastics read too.
const PLAIN_SCHEMA: u32 = 1;
/// The extension of a project file: `.mou` stays the zip of M5.
pub const FILE_EXTENSION: &str = ".mou.json";

/// Which body the anchors of a document are on (see the [module](self) documentation).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BodyStamp {
    /// The id of the base body.
    pub base: u32,
    /// The fingerprint of its topology.
    pub topology: u64,
}

impl BodyStamp {
    /// The stamp of `asset`, whose topology hash its decoding has checked.
    pub const fn of(asset: &BodyAsset) -> Self {
        Self {
            base: asset.meta.body_id,
            topology: asset.meta.topology_hash,
        }
    }
}

/// Why a file does not open. Nothing of it is read when it does not.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FileError {
    /// Not JSON at all.
    #[error("not JSON: {0}")]
    NotJson(String),
    /// JSON, but neither a project file nor a document.
    #[error("not a project")]
    NotAProject,
    /// A project of a later schema than [`FILE_SCHEMA`]: made with a newer version.
    #[error("schema {schema}, newer than {FILE_SCHEMA}")]
    Newer { schema: u32 },
    /// Made on another body: another base, or another topology of it.
    #[error("made on another body")]
    OtherBody,
    /// A project or a document of this version that is not valid: a field missing or out of
    /// its rules, a broken invariant, an anchor off the body.
    #[error("invalid document: {0}")]
    Invalid(String),
    /// More lines than [`LINES_MAX`], or more nodes than [`NODES_MAX`].
    #[error("{lines} lines and {nodes} nodes, too many")]
    TooLarge { lines: usize, nodes: usize },
}

/// The lines of the largest file opened. The largest reference garment has 18, and the time to open a
/// file grows with the square of them: 1.4 s for these, minutes for ten times as many, with the open
/// work shut in behind.
pub const LINES_MAX: usize = 2000;
/// The nodes of the largest file opened.
pub const NODES_MAX: usize = 20_000;

/// Writes the project file of `doc`, made on `body`, into `out` (cleared first): pretty JSON
/// and a final newline, like the reference garments. Reuses the capacity of `out`.
///
/// # Panics
/// Never: a [`Document`] always serializes, and to UTF-8.
pub fn write_project(doc: &Document, body: BodyStamp, out: &mut String) {
    let elastic = doc.edges.bands().elastics().len() > 0;
    let envelope = EnvelopeOut {
        format: FILE_FORMAT,
        schema: if elastic { FILE_SCHEMA } else { PLAIN_SCHEMA },
        body: StampOut {
            base: body.base,
            topology: Hex(body.topology),
        },
        document: doc,
    };
    let mut bytes = std::mem::take(out).into_bytes();
    bytes.clear();
    serde_json::to_writer_pretty(&mut bytes, &envelope).expect("a document serializes");
    bytes.push(b'\n');
    *out = String::from_utf8(bytes).expect("serde_json writes UTF-8");
}

/// Reads a project file made on `body`, or a bare [`Document`] on its base body. Checks the
/// envelope and the document's own invariants; whether its anchors are on triangles of the
/// body is for the caller, who has the body (the engine refuses them as
/// [`FileError::Invalid`]).
///
/// # Errors
/// See [`FileError`]. The checks go in this order: JSON, format, schema, body, document, size.
pub fn read_project(json: &str, body: BodyStamp) -> Result<Document, FileError> {
    let doc = read_any(json, body)?;
    let (lines, nodes) = (doc.lines.curve_count(), doc.lines.node_count());
    if lines > LINES_MAX || nodes > NODES_MAX {
        return Err(FileError::TooLarge { lines, nodes });
    }
    Ok(doc)
}

/// [`read_project`], whatever the size.
fn read_any(json: &str, body: BodyStamp) -> Result<Document, FileError> {
    let head: Head = serde_json::from_str(json).map_err(|err| match err.classify() {
        serde_json::error::Category::Data => FileError::NotAProject,
        _ => FileError::NotJson(err.to_string()),
    })?;
    if !json.trim_start().starts_with('{') {
        // An array reads into a struct too, by position.
        return Err(FileError::NotAProject);
    }
    let Some(format) = head.format else {
        if head.avatar.is_none() {
            return Err(FileError::NotAProject);
        }
        let doc: Document =
            serde_json::from_str(json).map_err(|err| FileError::Invalid(err.to_string()))?;
        if doc.avatar.base != body.base {
            return Err(FileError::OtherBody);
        }
        return Ok(doc);
    };
    if format.as_str() != Some(FILE_FORMAT) {
        return Err(FileError::NotAProject);
    }
    let schema = match head.schema.as_ref().and_then(Value::as_u64) {
        Some(0) | None => return Err(FileError::Invalid("schema".to_owned())),
        Some(s) => u32::try_from(s).unwrap_or(u32::MAX),
    };
    if schema > FILE_SCHEMA {
        return Err(FileError::Newer { schema });
    }
    let stamp = head
        .body
        .as_ref()
        .and_then(stamp_of)
        .ok_or_else(|| FileError::Invalid("body".to_owned()))?;
    if stamp != body {
        return Err(FileError::OtherBody);
    }
    if head.document.is_none() {
        return Err(FileError::Invalid("no document".to_owned()));
    }
    let doc = upgrade(schema, json)?;
    if doc.avatar.base != body.base {
        return Err(FileError::Invalid(format!(
            "the document is on base body {}, the file on {}",
            doc.avatar.base, body.base
        )));
    }
    Ok(doc)
}

/// The document of a project of `schema` (1 ..= [`FILE_SCHEMA`]), brought to this version.
///
/// The document of schema 2 is that of schema 1 with elastics among the bands: one reader for both.
///
/// Every schema a released build has written opens here, forever. When [`FILE_SCHEMA`]
/// rises, the previous schema gets an arm that reads its document as it was and migrates
/// it, and a file of it goes in `tests/data/file/` (`tests/file_json.rs` opens one of each
/// schema up to the current one).
fn upgrade(schema: u32, json: &str) -> Result<Document, FileError> {
    match schema {
        PLAIN_SCHEMA | FILE_SCHEMA => serde_json::from_str::<EnvelopeIn>(json)
            .map(|envelope| envelope.document)
            .map_err(|err| FileError::Invalid(err.to_string())),
        _ => Err(FileError::Invalid(format!("no reader for schema {schema}"))),
    }
}

/// The top level of a file, without reading the document: enough to tell what it is.
/// Unknown fields are ignored, as in [`Document`].
#[derive(Deserialize)]
struct Head {
    format: Option<Value>,
    schema: Option<Value>,
    body: Option<Value>,
    document: Option<IgnoredAny>,
    /// The first field of a bare document.
    avatar: Option<IgnoredAny>,
}

/// An envelope of schema 1 or 2, past its checks: only the document is left to read.
#[derive(Deserialize)]
struct EnvelopeIn {
    document: Document,
}

/// `{ "base": u32, "topology": "<16 hex digits>" }`, or `None`.
fn stamp_of(value: &Value) -> Option<BodyStamp> {
    let base = u32::try_from(value.get("base")?.as_u64()?).ok()?;
    let hex = value.get("topology")?.as_str()?;
    if hex.len() != 16 || !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    let topology = u64::from_str_radix(hex, 16).ok()?;
    Some(BodyStamp { base, topology })
}

#[derive(Serialize)]
struct EnvelopeOut<'a> {
    format: &'static str,
    schema: u32,
    body: StampOut,
    document: &'a Document,
}

#[derive(Serialize)]
struct StampOut {
    base: u32,
    topology: Hex,
}

/// A `u64` as 16 lowercase hex digits, written without an intermediate string.
struct Hex(u64);

impl fmt::Display for Hex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}

impl Serialize for Hex {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: BodyStamp = BodyStamp {
        base: 1,
        topology: 0x0123_4567_89ab_cdef,
    };

    #[test]
    fn the_envelope_has_its_shape() {
        let mut out = String::new();
        write_project(&Document::default(), BODY, &mut out);
        assert!(
            out.starts_with(
                "{\n  \"format\": \"moulage-project\",\n  \"schema\": 1,\n  \"body\": {\n    \"base\": 1,\n    \"topology\": \"0123456789abcdef\"\n  },\n  \"document\": {\n"
            ),
            "{out}"
        );
        assert!(out.ends_with("}\n"));
        assert_eq!(read_project(&out, BODY), Ok(Document::default()));
    }

    #[test]
    fn every_refusal_has_its_reason() {
        let mut ok = String::new();
        write_project(&Document::default(), BODY, &mut ok);
        let with = |from: &str, to: &str| ok.replacen(from, to, 1);
        for (json, want) in [
            ("{".to_owned(), "notJson"),
            ("[1, 2]".to_owned(), "notAProject"),
            ("[]".to_owned(), "notAProject"),
            ("42".to_owned(), "notAProject"),
            ("{\"name\": \"gonna\"}".to_owned(), "notAProject"),
            (with("moulage-project", "other"), "notAProject"),
            (with("\"schema\": 1", "\"schema\": 3"), "newer"),
            (with("\"schema\": 1", "\"schema\": 0"), "invalid"),
            (with("\"schema\": 1", "\"schema\": \"1\""), "invalid"),
            (with("\"base\": 1", "\"base\": 2"), "otherBody"),
            (with("0123456789abcdef", "0123456789abcdee"), "otherBody"),
            (with("0123456789abcdef", "0123456789ABCDEF"), "invalid"),
            (with("\"document\"", "\"documento\""), "invalid"),
            (with("\"height\"", "\"heigth\""), "invalid"),
        ] {
            let got = match read_project(&json, BODY) {
                Err(FileError::NotJson(_)) => "notJson",
                Err(FileError::NotAProject) => "notAProject",
                Err(FileError::Newer { schema: 3 }) => "newer",
                Err(FileError::OtherBody) => "otherBody",
                Err(FileError::Invalid(_)) => "invalid",
                other => panic!("{json}: {other:?}"),
            };
            assert_eq!(got, want, "{json}");
        }
    }

    #[test]
    fn a_bare_document_opens_on_its_base_body() {
        let bare = serde_json::to_string(&Document::default()).unwrap();
        assert_eq!(read_project(&bare, BODY), Ok(Document::default()));
        let other = BodyStamp { base: 2, ..BODY };
        assert_eq!(read_project(&bare, other), Err(FileError::OtherBody));
    }
}
