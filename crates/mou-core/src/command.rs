//! Commands sent by the UI to the core (D7, D9, D23).
//!
//! A command is never answered: [`Engine::submit`](crate::Engine::submit) queues it and the
//! effects reach the UI through the next [`UiUpdate`](crate::UiUpdate). Rejections become
//! [`Event::CommandRejected`](crate::Event::CommandRejected).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::doc::Measurement;
use crate::edit::{Edit, GestureId};
use crate::flounces::FlounceSpec;
use crate::lines::CurveId;
use crate::pieces::{EdgeKey, PieceId};
use crate::refs::RefLineKey;

/// Everything the UI can ask the core.
///
/// The UI forwards devices and intentions; the core does picking, hit tests and snapping and
/// produces the edits (D23). Commands that change the document ([`Command::Edit`],
/// [`Command::ApplySize`], [`Command::DeleteSelection`] and the tool gestures of
/// [`Command::Pointer`]) enter the undo history; everything else is view state (D24).
///
/// Every variant is a struct, also the empty ones: serde ignores unknown fields on internally
/// tagged unit variants even with `deny_unknown_fields`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Command {
    /// Sets a measurement (the measurement sliders), the tailoring form (the switch
    /// "Manichino" of the body panel), the ease of the garment (the control "Vestibilità",
    /// `setEase`), the kind of a curve (the contextual bar), the name
    /// of a piece (its name field), the copies of a piece (the switch "Taglia 2, uno in
    /// specchio"), a seam allowance or a hem drop (a value typed or nudged for the selected
    /// edge; dragging goes through [`Command::PatternPointer`]), the mirror (the switch
    /// "Specchio" of the lines, `setSymmetry`), the kind of a centre edge (Piega / Cucitura
    /// / Aperto, `setEdgeCentre`), the opening of an edge (the double tap that closes it,
    /// `setEdgeSpread` with `ratio: null`; dragging its handles goes through
    /// [`Command::PatternPointer`]) or the switch "Arriccia" of a free edge
    /// (`setEdgeGathered`), the closure of a line (`setClosure`, its length taken to the
    /// nearest centimetre), its waistband (`setBand`, its height taken to the nearest
    /// 5 mm) or its cuff (`setCuff`, the same). Only [`Edit::SetMeasurement`], [`Edit::SetForm`],
    /// [`Edit::SetEase`], [`Edit::SetCurveKind`], [`Edit::SetPieceName`], [`Edit::SetPieceCopies`],
    /// [`Edit::SetEdgeAllowance`], [`Edit::SetCurveDrop`], [`Edit::SetSymmetry`],
    /// [`Edit::SetEdgeCentre`], [`Edit::SetEdgeSpread`], [`Edit::SetEdgeGathered`],
    /// [`Edit::SetClosure`], [`Edit::SetSlit`], [`Edit::SetPocket`], [`Edit::SetBand`],
    /// [`Edit::SetFacing`] and [`Edit::SetCuff`] are accepted: the other line and piece edits
    /// are produced by the core from pointer gestures (D23) and are rejected as `malformed`. A
    /// `SetCurveKind`, a `SetPieceCopies`, a `SetSymmetry`, a `SetEdgeCentre` or a
    /// `SetEdgeGathered` is a tap: its gesture is closed at once. The edits of a `SetForm`,
    /// `SetEase`, `SetPieceName`, `SetEdgeAllowance`, `SetCurveDrop`, `SetEdgeSpread`,
    /// `SetClosure`, `SetBand` or `SetCuff` gesture merge, like those of a measurement:
    /// one undo step until the control sends [`Command::EndGesture`].
    ///
    /// All the edits of one `gesture` form one undo step, until the gesture is closed by
    /// [`Command::EndGesture`] (or by undo, redo, or an edit of another gesture). Without a
    /// gesture every edit is a step of its own.
    Edit {
        edit: Edit,
        gesture: Option<GestureId>,
    },
    /// Reverts the open gesture `gesture` without leaving anything to redo. Sent on
    /// `pointercancel`, `lostpointercapture`, `blur` and when the page is hidden. Does
    /// nothing if `gesture` is not open.
    CancelGesture {
        gesture: GestureId,
    },
    /// Closes the gesture `gesture`, keeping what it did: later edits with the same id open a
    /// new undo step and the gesture can no longer be cancelled. Sent when a slider is
    /// released. Does nothing if `gesture` is not open. A pointer gesture is closed by its
    /// [`PointerPhase::Up`] instead.
    EndGesture {
        gesture: GestureId,
    },
    Undo {},
    Redo {},
    /// Turns the performance overlay (and the `perf` section of the updates) on or off.
    SetPerfOverlay {
        enabled: bool,
    },
    /// The language of the names the core gives and of the print. Not an edit: nothing to undo,
    /// nothing in the document (M9). The UI sends it before its first update.
    SetLanguage {
        lang: Lang,
    },
    /// Switches between the modes. Clears selection and hover.
    SetMode {
        mode: Mode,
    },
    /// A pointer event in canvas CSS px (D15). Each `pointerdown` starts a gesture with a new
    /// id; `Up` closes it keeping its edits, `Cancel` reverts it (like
    /// [`Command::CancelGesture`]). The UI sends at most one `Move` per frame, the last one.
    Pointer {
        phase: PointerPhase,
        x_px: f32,
        y_px: f32,
        role: PointerRole,
        device: PointerDevice,
        gesture: GestureId,
    },
    /// The pointer hovers at a point without pressing (mouse, pen in range). At most one per
    /// frame, the last one. In the lines mode the core reports what is under it, whether a drag
    /// moves it and where a line would start (`interaction.hover`, `interaction.hoverMoves`,
    /// `interaction.snap`); in the body mode, with a
    /// garment worn, whether it is over the cloth. During a pointer gesture it is ignored.
    Hover {
        x_px: f32,
        y_px: f32,
        device: PointerDevice,
    },
    /// The pointer left the canvas or the pen left its range.
    HoverEnd {},
    /// Orbits the camera by a drag of `dx_px`, `dy_px` CSS px.
    CameraOrbit {
        dx_px: f32,
        dy_px: f32,
    },
    /// Pans the camera by a drag of `dx_px`, `dy_px` CSS px.
    CameraPan {
        dx_px: f32,
        dy_px: f32,
    },
    /// Zooms by `factor` (> 1 closer) keeping the body point under (`x_px`, `y_px`) still.
    CameraZoom {
        factor: f32,
        x_px: f32,
        y_px: f32,
    },
    /// Shows the body from the side of `view`: whole, or, where the user zoomed in, what is looked at
    /// from as near as it is. The same again shows it whole.
    CameraView {
        view: ViewPreset,
    },
    /// Sets every measurement to those of a size of the size table. One undo step.
    ApplySize {
        size: u32,
        gesture: GestureId,
    },
    /// "Cuci il centro" (D157): sews the centres of `piece` that keep it off the fold, when the
    /// table refuses it as [`NotOnFold`](crate::PatternRefusal::NotOnFold); does nothing for any
    /// other piece. The core says which: the one on the fold; of two, the back, and the front
    /// too if it goes under the crotch. One undo step.
    SewCentres {
        piece: PieceId,
        gesture: GestureId,
    },
    /// The chip "Cerniera" (M8-T13). `on`: puts a zip on the seam along `curve`, a line or a
    /// centre, as `InteractionView.closure` says it: from the end that opens the garment, as long
    /// as the core proposes. If `EntryView.remedy` or `EntryView.also` is on that line, it puts
    /// both, on all their lines, also where one is already but too short. Off: takes it away, with the zips
    /// of the lines it goes on into. One undo step `setClosure`. Does nothing where no zip can go
    /// (`ClosureChip.problem`), or for a line that already is as asked; a line that is not sewn
    /// is rejected as `unknownId`.
    SetZip {
        curve: CurveId,
        on: bool,
        gesture: GestureId,
    },
    /// The fly over the zip of the centre front (M8). `on`: covers the zip that is there, its
    /// length brought between 100 and 200 mm, or puts one with its fly, 160 mm long unless the
    /// garment asks for another length. Off: leaves the plain zip; `setZip` takes both away. One
    /// undo step `setClosure`. Does nothing for a centre that already is as asked, or where no zip
    /// can go; a centre without a zip where no fly can be is rejected as `noFly`; a line that is not the centre front, or is not sewn, is rejected as `unknownId`.
    SetFly {
        curve: CurveId,
        on: bool,
        gesture: GestureId,
    },
    /// The chip "Spacco" (M8). `on`: leaves the seam along `curve`, a line or a centre, open
    /// from the hem up, as `InteractionView.slit` says it: 20 cm, or as much as there is room
    /// for. Off: sews it again. A zip on the same line stays. One undo step `setSlit`. Does
    /// nothing where no slit can go (`ClosureChip.problem`), or for a line that already is as
    /// asked; a line that is not sewn is rejected as `unknownId`.
    SetSlit {
        curve: CurveId,
        on: bool,
        gesture: GestureId,
    },
    /// The flounce of the garment (M8, `docs/plans/M8-volant.md`), sewn on the line or the centre
    /// `curve`: puts it there or changes it, its depth taken to the nearest 5 mm; `null` takes it
    /// away. Beyond the limits it is rejected as `outOfRange`, on a line that does not exist as
    /// `unknownId`, and as `oneFlounce` while another line has one: a garment has one at most. A
    /// flounce whose line is gone does not count, and gives way. All those of one `gesture` are
    /// one undo step `setFlounce`, until [`Command::EndGesture`]. Whether the line can take a
    /// flounce is said after, by [`PatternView::flounces`](crate::PatternView::flounces).
    SetFlounce {
        curve: CurveId,
        flounce: Option<FlounceSpec>,
        gesture: GestureId,
    },
    /// The shirt collar of the neckline along `curve` (M10, `docs/plans/M10-colletto.md`). `on`: puts
    /// it there, 45 mm at the centre back, and in the same step the buttons down the centre front it
    /// needs to open, as `InteractionView.collar` says before (`addsButtons`). Off: takes it away; the
    /// buttons stay. All those of one `gesture`, with the edits beside them, are one undo step
    /// `setCollar`, until [`Command::EndGesture`]. Does nothing where no collar can go
    /// (`CollarChip.problem`), or for a line that already is as asked; a line that does not exist is
    /// rejected as `unknownId`.
    SetCollar {
        curve: CurveId,
        on: bool,
        gesture: GestureId,
    },
    /// The neckline along `curve` finished with a strip cut on the bias: the collar, the facing or the
    /// waistband it has, on any line of that border, go in one undo step `setBias`, until
    /// [`Command::EndGesture`]. The buttons of the collar stay. Does nothing where there is none of them;
    /// a line that does not exist is rejected as `unknownId`.
    SetBias {
        curve: CurveId,
        gesture: GestureId,
    },
    /// The way out where a collar would shut the wearer out (`CollarChip.zipMm`): a zip down the
    /// centre front from the neckline `curve`, the front sewn where it was cut on the fold, one undo
    /// step `setClosure`. The collar can go there afterwards. Does nothing where the chip offers none.
    SetFrontZip {
        curve: CurveId,
        gesture: GestureId,
    },
    /// The cuff of the end of a sleeve along `curve` (M10), `mm` high, taken to the nearest 5 mm; `null`
    /// takes it away. The finished sleeve ends where it was drawn, cuff included: at the
    /// [`Command::EndGesture`] of the gesture the line goes up the arm by the height, by the
    /// difference when the height changes, and comes back down with `null`. Until then the cuff alone
    /// changes. It goes no higher than there is room for up the sleeve (`CuffChip.mostMm`), and does
    /// nothing without room for the lowest cuff. All those of one `gesture`, with the line, are one
    /// undo step `setCuff`. Beyond the limits it is rejected as `outOfRange`, on a line that does not
    /// exist as `unknownId`.
    SetCuff {
        curve: CurveId,
        mm: Option<f64>,
        gesture: GestureId,
    },
    /// The elastic of the waist along `curve` (M11), `mm` wide, taken to the nearest 5 mm; `null` takes it
    /// away. The waist then opens for the hips to pass, size by size, and the elastic holds it as it was
    /// traced. One that was not there takes away, in the same undo step `setElastic`, what
    /// `losses.elastic` said: the zip or the fly, the buttons or the open centre, the waistband, the
    /// facing or the flounce of that waist. It does nothing where the chip offers none
    /// (`InteractionView.elastic`, `ElasticChip.problem`); and if the pieces turn out not to open enough,
    /// the whole step is taken back and the chip says so. Beyond the limits it is rejected as `outOfRange`,
    /// on a line that does not exist as `unknownId`.
    SetElastic {
        curve: CurveId,
        mm: Option<f64>,
        gesture: GestureId,
    },
    /// The chip "Tasca" (M8). `on`: puts a pocket in the seam along `curve`, as
    /// `InteractionView.pocket` says it. Off: takes it away. One undo step `setPocket`. Does
    /// nothing where no pocket can go (`PocketChip.problem`), or for a line that already is as
    /// asked; a line that takes none is rejected as `unknownId`.
    SetPocket {
        curve: CurveId,
        on: bool,
        gesture: GestureId,
    },
    /// Buttons down a centre (M8). `mm`: every piece along the centre `curve` is buttoned, with
    /// buttons of that diameter, whole mm from 8 to 30. `null`: those that are go back to their
    /// default. One undo step `setEdgeCentre`; one piece alone is set with that edit. Does nothing
    /// where all already is as asked; a line that is no centre, or one no piece is along, is
    /// rejected as `unknownId`.
    SetButtons {
        curve: CurveId,
        mm: Option<u8>,
        gesture: GestureId,
    },
    /// Lights up the ring of a measurement on the body while its control is touched; `null`
    /// turns it off.
    HighlightMeasurement {
        key: Option<Measurement>,
    },
    /// Deletes the selected line, node or piece. One undo step.
    DeleteSelection {
        gesture: GestureId,
    },
    /// Selects piece `id`, as a tap on it does: the UI sends it when its chip in the list is
    /// touched. An id the document does not have is rejected as `unknownId`.
    SelectPiece {
        id: PieceId,
    },
    /// Selects curve `id`, in any mode: the UI sends it when the warning of a line that does
    /// not cut is touched, and the line is lit on the body. An id the document does not have
    /// is rejected as `unknownId`.
    SelectCurve {
        id: CurveId,
    },
    /// Clears the selection.
    Deselect {},
    /// Shows or hides the landmark points on the body (the `anchors` section).
    SetAnchors {
        enabled: bool,
    },
    /// Opens a document in place of the current one: `json` is a project file (`.mou.json`,
    /// what [`Command::SaveDocument`] gives: the envelope of D47 around the document) or the
    /// bare JSON of a `Document`, as in `tests/golden/<garment>/project.json` (the examples).
    /// The file is checked whole (format, schema, body, the invariants of every part, every
    /// anchor and seed on a triangle of the body); one that does not pass is rejected as
    /// `invalidDocument`, with the reason in the event (`document`), and nothing changes.
    ///
    /// One undo step (labelled `loadDocument`) whose undo gives the previous document back;
    /// a document equal to the current one is no step. Clears the selection and the hover,
    /// and closes the open gesture. Ignored while the line tool is drawing, like an undo.
    LoadDocument {
        json: String,
    },
    /// Opens an example garment (the menu "Esempi", `?esempio=`) on the body as it is:
    /// `json` is a file as for `loadDocument`, and checked as for it, of which the lines,
    /// the pieces and the settings of the cutting are taken, and the body (measurements and
    /// form) is kept (M2 review M1): whoever set their own measurements and opens an example
    /// gets it at their size. One undo step, labelled `loadDocument` like an opened document,
    /// with the same effects; an example equal to what there is is no step.
    OpenExample {
        json: String,
    },
    /// Writes the project file of the document as it is at this point of the queue (D47)
    /// into a buffer of the core: [`Event::DocumentReady`](crate::Event::DocumentReady) says
    /// it is there, and `MouApp.takeDocument()` hands it over (once: the buffer is then
    /// released). Not an undo step and no change of the document; works in every mode, also
    /// during a gesture (the document then holds what the gesture did so far).
    SaveDocument {},
    /// A pointer event on the table of the pattern mode (D40, D41), with the point in table
    /// mm (`atMm`: x to the right, y downwards, the frame of `PatternView.tableMm`) and what
    /// the UI found under it (`target`: every element of the table carries its piece and
    /// line). The core computes the values. Only in the pattern mode; ignored elsewhere.
    ///
    /// | Gesture | Effect |
    /// | --- | --- |
    /// | Drag from a `margin` | The seam allowance of that edge follows the pointer: the distance from the seam line, kept at the offset it was grabbed with, in steps of 1 mm, in `[0, 50]`; one undo step `setAllowance` |
    /// | Drag from a hem `edge` (`PatternEdgeView.hem`) | The hem drop of its line follows the pointer downwards, in steps of 5 mm, in `[0, 1500]`; past the drop at which a piece would cross itself it stops at the last that fits, and that piece says why (`refused`); one undo step `setHemDrop` |
    /// | Drag from a `closure`, the slider of a zip | The length of the zip follows the pointer along the seam, in steps of 10 mm, and on into the line that goes on from it (a side below the waist); at the end of the seam it opens it all (`ClosureChip.whole`); one undo step `setClosure` |
    /// | Two taps on the same `closure` within 450 ms | Take the zip away, one undo step |
    /// | `down` on a `margin`, an `edge` or a `closure` | Selects the edge (`SelectionView::Edge`) |
    /// | Tap (`down` and `up`) on a `piece` or on `none` | Selects the piece, or deselects |
    ///
    /// A `down` starts a gesture with a new id; `up` closes it keeping its edits, `cancel`
    /// reverts them. Panning and zooming the table are UI state (D40) and never reach the
    /// core: a gesture that turns into a pan is cancelled. A `down` while a gesture of the
    /// line tool edits the body is ignored; a `down` of the body tool closes an open gesture
    /// of the table, keeping it. While a drag of the table edits, undo, redo, edits from the
    /// UI, sizes, modes and documents wait, as for the line tool.
    PatternPointer {
        phase: PointerPhase,
        gesture: GestureId,
        at_mm: [f32; 2],
        target: PatternTarget,
    },
    /// Shows the sheets of a print on the table (D41): `paper` lays the pieces out on its
    /// sheets and the `pattern` section carries the grid and where each piece goes
    /// (`PatternView.pages`), kept up to date while the pieces change; `null` turns the
    /// preview off. View state: never undone. Only in the pattern mode (ignored elsewhere);
    /// leaving the mode turns it off.
    ///
    /// `sizes`, as in [`Command::ExportPdf`]: the sizes the PDF is asked with, for its pages
    /// (`PagesView.pdf`) and nothing else, the sheets shown stay those of the body as it is. Their
    /// check is started if it is needed.
    PreviewPrint {
        paper: Option<Paper>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(optional, as = "Option<Vec<u32>>")]
        #[allow(clippy::box_collection, reason = "the size of a command, see below")]
        sizes: Box<Vec<u32>>,
    },
    /// Writes the PDF of the pattern on `paper` (D38) into a buffer of the core.
    ///
    /// First everything still pending is finished, with no time cap: curves still `stale`,
    /// the cut, flattenings in steps, cut lines; the PDF is that of the document as it is,
    /// the same bytes whatever the frames before did. Then
    /// [`Event::ExportReady`](crate::Event::ExportReady) says how many bytes and pages it
    /// has, and `MouApp.takeExport()` hands them over (once: the buffer is then released).
    /// If something stops the print the command is rejected as `notPrintable`, with the
    /// reason in the event (`print`), and there is no buffer.
    ///
    /// `title` is written on the cover, and is the PDF title: `null` or empty gives
    /// "Pattern" ("Cartamodello"). Rules of a piece name (at most 40 characters, no control characters):
    /// otherwise `invalidName`. The size on the cover is that of the body when it has the
    /// measurements of a size of the table ("Size IT 44"), "Made to measure" otherwise.
    /// Works in every mode.
    ///
    /// `sizes` (M5-T09, D111; absent or empty: the print of the body as it is, above): the
    /// sizes of the table to print nested in each other on the same sheets, each piece of
    /// every size laid on the image of the seed of the piece in the largest, the grain in
    /// common, each size in a line of its own with its number along it. They are computed on
    /// the service engine of the check of the sizes ([`Command::CheckSizes`], D112), in
    /// slices, the table shown untouched: the event comes once the check of the document is
    /// done (at once if it already is). The document changing in between makes the check,
    /// and the print, start again from it. Rejected as `sizesNotPrintable`, with the size and
    /// the reason in the event (`sizes`), if a size is not of the table, or is blocked or has
    /// a warning that is not a note at that size, or its pieces are not those of the others,
    /// or the sizes together do not fit the paper. A size given twice counts once; a later
    /// `exportPdf` takes the place of one still waiting. `title` and `sizes` are boxed: a
    /// command stays within the 40 bytes of the queue of the bus.
    ExportPdf {
        paper: Paper,
        title: Option<Box<str>>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(optional, as = "Option<Vec<u32>>")]
        #[allow(clippy::box_collection, reason = "the size of a command, see below")]
        sizes: Box<Vec<u32>>,
    },
    /// Traces a line of the user over the reference line `line` of the body (the chip
    /// "Ricalca" when `InteractionView.referenceUnderPointer` names it): nodes about 60 mm
    /// apart along the reference, one smooth line (closed for a ring), one undo step
    /// labelled `drawLine`, and the line selected. With the mirror on, only the half on the
    /// left, its ends on the middle line. Rejected as `overlapsLine` if the reference already
    /// has a line along it (with the mirror on, the centre front and back are the middle
    /// line); nothing changes then.
    TraceReference {
        line: RefLineKey,
    },
    /// Lights up the reference line `line` on the body, the one the guide asks to trace
    /// (D104), in every mode; `null` turns it off. View state, like
    /// [`Command::HighlightMeasurement`]: never an undo step, never in the file. It stays lit
    /// until another `highlightReference`, whatever the document does.
    HighlightReference {
        line: Option<RefLineKey>,
    },
    /// The switch "Addosso": `on` puts the garment on the body and lets it fall (M4), `off`
    /// takes it away and the pieces are shown as before. View state, like
    /// [`Command::SetAnchors`]: never an undo step, never in the file. The state reached is
    /// in `DrapeView`; when the garment cannot be worn the switch stays off with a reason
    /// (`DrapeState::Unavailable`, D74).
    SetWorn {
        on: bool,
    },
    /// "Rimetti addosso": the garment starts again from the pose, as if it were just put on.
    /// Ignored when it is not worn. View state, never an undo step.
    Redrape {},
    /// Checks the garment at the nine sizes of the table, 38 to 54 (D111, D112): for each, how
    /// it prints (`ok`, `warn`, `blocked`, the conditions of the print bar) and its worst
    /// seam, in the `sizes` section (`SizesView`). Computed on a service scene, a slice per
    /// frame: the body and the table shown do not change. `sizes.running` is `true` until all
    /// nine are there. Asking again for the same document does nothing; a change of the
    /// document empties the check, and a check asked or running starts again once the
    /// document stops changing (a drag ended). Not an undo step, never in the file.
    CheckSizes {},
    /// Checks an answer of the model (M6-T05, D138, D139): `json` is the answer as the model
    /// wrote it (`docs/plans/M6.md` §3), passed by the UI without reading it. The core reads
    /// it, plans its edits on the body of the user and draws the garment on a service engine,
    /// a slice per frame; the `sketch` section says how it went (`SketchView`: `checking`,
    /// then `accepted`, `refused` with the problems and the text for the model, or
    /// `declined`). The document, the history and the scene shown do not change. `gesture`
    /// is the gesture the garment will be shown in once accepted (M6-T06). A `drawSketch`
    /// while another is being checked takes its place. Not an undo step, never in the file.
    /// `json` is boxed: a command stays within the 40 bytes of the queue of the bus.
    DrawSketch {
        json: Box<str>,
        gesture: GestureId,
    },
}

/// A language of the product (M9): [`mou_io::lang::Lang`] in the protocol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Lang {
    En,
    It,
}

impl Lang {
    /// The same language in `mou-io`, which writes the sentences.
    pub const fn to_print(self) -> mou_io::lang::Lang {
        match self {
            Self::En => mou_io::lang::Lang::En,
            Self::It => mou_io::lang::Lang::It,
        }
    }
}

/// The paper of a print (D38). A key: the UI turns it into words (D8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Paper {
    /// A4 sheets to glue together: home printer, 8 mm of each side not printed, sheets that
    /// overlap by 10 mm, crop marks at the corners.
    #[default]
    A4,
    /// A0 sheets: copy shop, 10 mm of each side not printed, a piece never across two
    /// sheets.
    A0,
}

impl Paper {
    /// The same paper in `mou-pattern`.
    pub const fn to_sheet(self) -> mou_pattern::sheet::Paper {
        match self {
            Self::A4 => mou_pattern::sheet::Paper::A4Tiled,
            Self::A0 => mou_pattern::sheet::Paper::A0,
        }
    }

    /// The paper of `mou-pattern` in the protocol.
    pub const fn from_sheet(paper: mou_pattern::sheet::Paper) -> Self {
        match paper {
            mou_pattern::sheet::Paper::A4Tiled => Self::A4,
            mou_pattern::sheet::Paper::A0 => Self::A0,
        }
    }
}

/// What the UI found under a pointer on the table ([`Command::PatternPointer`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum PatternTarget {
    /// The table between the pieces.
    None {},
    /// The inside of a piece.
    Piece { piece: PieceId },
    /// A stretch of the seam line of a piece: `curve` is the `curve` of its
    /// `PatternEdgeView`.
    Edge { piece: PieceId, curve: CurveId },
    /// The band of the seam allowance outside such a stretch, up to the cut line.
    Margin { piece: PieceId, curve: CurveId },
    /// One of the two handles of the opening of the selected edge (D51): `edge` is
    /// `{piece, curve}` of its `PatternEdgeView`, `end` which end of the stretch it sits at.
    Spread { edge: EdgeKey, end: EdgeEnd },
    /// The slider of a zip (`ClosureMarkView.slider`): the piece it is drawn on and the line of
    /// its closure.
    Closure { piece: PieceId, curve: CurveId },
    /// The end of a slit, where the sewing starts (`PatternView.slitMarks`, the one with
    /// `slider`): the piece it is drawn on and the line of the slit.
    Slit { piece: PieceId, curve: CurveId },
}

/// An end of a stretch of the outline (`PatternEdgeView.span`): `first` at its first point,
/// `last` at its last. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum EdgeEnd {
    First,
    Last,
}

impl PatternTarget {
    /// The edge of a `Edge`, `Margin`, `Spread`, `Closure` or `Slit` target.
    pub const fn edge(self) -> Option<EdgeKey> {
        match self {
            Self::Edge { piece, curve }
            | Self::Margin { piece, curve }
            | Self::Closure { piece, curve }
            | Self::Slit { piece, curve } => Some(EdgeKey { piece, curve }),
            Self::Spread { edge, .. } => Some(edge),
            Self::None {} | Self::Piece { .. } => None,
        }
    }
}

// The bus moves every command through its queue: an edit (32 bytes) and its gesture. A
// payload bigger than that (`LoadDocument` holds its JSON as a `String`) goes in a heap
// buffer, not inline (benchmarks `core/edit_merged`, `core/undo_redo`).
const _: () = assert!(size_of::<Command>() <= 40);

impl Command {
    /// `true` if every float of the command is finite. Commands that are not are rejected as
    /// `notFinite` (JSON has no NaN, but `1e39` parses to an infinite `f32`).
    pub fn is_finite(&self) -> bool {
        match *self {
            Self::Pointer { x_px, y_px, .. }
            | Self::Hover { x_px, y_px, .. }
            | Self::CameraOrbit {
                dx_px: x_px,
                dy_px: y_px,
            }
            | Self::CameraPan {
                dx_px: x_px,
                dy_px: y_px,
            } => x_px.is_finite() && y_px.is_finite(),
            Self::CameraZoom { factor, x_px, y_px } => {
                factor.is_finite() && x_px.is_finite() && y_px.is_finite()
            }
            Self::PatternPointer { at_mm, .. } => at_mm.iter().all(|v| v.is_finite()),
            // Edits are validated by the document.
            Self::Edit { .. }
            | Self::CancelGesture { .. }
            | Self::EndGesture { .. }
            | Self::Undo {}
            | Self::Redo {}
            | Self::SetPerfOverlay { .. }
            | Self::SetLanguage { .. }
            | Self::SetMode { .. }
            | Self::HoverEnd {}
            | Self::CameraView { .. }
            | Self::ApplySize { .. }
            | Self::SewCentres { .. }
            | Self::SetZip { .. }
            | Self::SetFly { .. }
            | Self::SetSlit { .. }
            | Self::SetFlounce { .. }
            | Self::SetCollar { .. }
            | Self::SetBias { .. }
            | Self::SetFrontZip { .. }
            | Self::SetCuff { .. }
            | Self::SetElastic { .. }
            | Self::SetPocket { .. }
            | Self::SetButtons { .. }
            | Self::HighlightMeasurement { .. }
            | Self::DeleteSelection { .. }
            | Self::SelectPiece { .. }
            | Self::SelectCurve { .. }
            | Self::Deselect {}
            | Self::SetAnchors { .. }
            | Self::SetWorn { .. }
            | Self::Redrape {}
            | Self::LoadDocument { .. }
            | Self::OpenExample { .. }
            | Self::SaveDocument {}
            | Self::PreviewPrint { .. }
            | Self::ExportPdf { .. }
            | Self::TraceReference { .. }
            | Self::HighlightReference { .. }
            | Self::CheckSizes {}
            | Self::DrawSketch { .. } => true,
        }
    }
}

/// The modes of the interface (D26, D41). The pattern mode appears when it exists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Sizes and measurements; dragging always orbits.
    #[default]
    Body,
    /// Drawing lines on the body.
    Lines,
    /// Turning the regions closed by the lines into pieces of fabric (D41).
    Pieces,
    /// The body next to the table with the flattened pieces (D41). On the body the pointer
    /// orbits, as in the body mode; the table is drawn by the UI from [`PatternView`].
    ///
    /// [`PatternView`]: crate::update::PatternView
    Pattern,
}

/// Phase of a pointer gesture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum PointerPhase {
    Down,
    Move,
    Up,
    Cancel,
}

/// What the UI decided a pointer gesture means, from the device and the buttons (D26). The
/// gesture map lives only in the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum PointerRole {
    /// The implicit tool of the current mode. In the body mode it pulls the garment worn if
    /// it is under the press, and orbits otherwise.
    Tool,
    Orbit,
    Pan,
}

/// The device of a pointer event. Sets the hit and snap radii.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum PointerDevice {
    Mouse,
    Touch,
    Pen,
}

/// Preset camera views.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ViewPreset {
    Front,
    Back,
    /// Looking at the body's left side.
    Left,
    /// Looking at the body's right side.
    Right,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::too_many_lines, reason = "one entry per command")]
    fn all_commands() -> Vec<Command> {
        let edit = Edit::SetMeasurement {
            key: Measurement::Waist,
            value_mm: 731.25,
        };
        vec![
            Command::Edit {
                edit: edit.clone(),
                gesture: Some(GestureId(3)),
            },
            Command::Edit {
                edit,
                gesture: None,
            },
            Command::CancelGesture {
                gesture: GestureId(3),
            },
            Command::Undo {},
            Command::Redo {},
            Command::SetPerfOverlay { enabled: true },
            Command::EndGesture {
                gesture: GestureId(3),
            },
            Command::SetMode { mode: Mode::Lines },
            Command::Pointer {
                phase: PointerPhase::Down,
                x_px: 10.5,
                y_px: -2.0,
                role: PointerRole::Tool,
                device: PointerDevice::Pen,
                gesture: GestureId(9),
            },
            Command::Hover {
                x_px: 1.0,
                y_px: 2.0,
                device: PointerDevice::Mouse,
            },
            Command::HoverEnd {},
            Command::CameraOrbit {
                dx_px: 3.0,
                dy_px: -4.0,
            },
            Command::CameraPan {
                dx_px: 0.5,
                dy_px: 0.25,
            },
            Command::CameraZoom {
                factor: 1.25,
                x_px: 100.0,
                y_px: 200.0,
            },
            Command::CameraView {
                view: ViewPreset::Back,
            },
            Command::ApplySize {
                size: 42,
                gesture: GestureId(10),
            },
            Command::HighlightMeasurement {
                key: Some(Measurement::Hips),
            },
            Command::HighlightMeasurement { key: None },
            Command::DeleteSelection {
                gesture: GestureId(11),
            },
            Command::Deselect {},
            Command::SetAnchors { enabled: true },
            Command::SelectPiece { id: PieceId(4) },
            Command::SelectCurve { id: CurveId(7) },
            Command::PreviewPrint {
                paper: Some(Paper::A0),
                sizes: Box::default(),
            },
            Command::PreviewPrint {
                paper: None,
                sizes: Box::default(),
            },
            Command::ExportPdf {
                paper: Paper::A4,
                title: Some("Gonna".into()),
                sizes: Box::default(),
            },
            Command::ExportPdf {
                paper: Paper::A0,
                title: None,
                sizes: Box::new(vec![42, 44, 46]),
            },
            Command::Edit {
                edit: Edit::SetForm { amount: 0.0 },
                gesture: Some(GestureId(4)),
            },
            Command::OpenExample { json: "{}".into() },
            Command::SaveDocument {},
            Command::Edit {
                edit: Edit::SetEase { mm: 12.5 },
                gesture: Some(GestureId(6)),
            },
            Command::TraceReference {
                line: RefLineKey::Waist,
            },
            Command::HighlightReference {
                line: Some(RefLineKey::Hips),
            },
            Command::HighlightReference { line: None },
            Command::DrawSketch {
                json: "{}".into(),
                gesture: GestureId(12),
            },
            Command::SewCentres {
                piece: PieceId(2),
                gesture: GestureId(11),
            },
        ]
    }

    #[test]
    fn every_command_round_trips() {
        for cmd in all_commands() {
            let json = serde_json::to_string(&cmd).unwrap();
            let back: Command = serde_json::from_str(&json).unwrap();
            assert_eq!(back, cmd, "{json}");
        }
    }

    #[test]
    fn the_language_is_two_letters() {
        for (json, lang) in [
            (r#"{"type":"setLanguage","lang":"en"}"#, Lang::En),
            (r#"{"type":"setLanguage","lang":"it"}"#, Lang::It),
        ] {
            let command = Command::SetLanguage { lang };
            assert_eq!(serde_json::to_string(&command).unwrap(), json);
            assert_eq!(serde_json::from_str::<Command>(json).unwrap(), command);
        }
    }

    #[test]
    fn json_shape() {
        let all = all_commands();
        let cases = [
            (
                r#"{"type":"edit","edit":{"type":"setMeasurement","key":"waist","valueMm":731.25},"gesture":3}"#,
                0,
            ),
            (r#"{"type":"cancelGesture","gesture":3}"#, 2),
            (r#"{"type":"undo"}"#, 3),
            (r#"{"type":"setPerfOverlay","enabled":true}"#, 5),
            (r#"{"type":"endGesture","gesture":3}"#, 6),
            (r#"{"type":"setMode","mode":"lines"}"#, 7),
            (
                r#"{"type":"pointer","phase":"down","xPx":10.5,"yPx":-2.0,"role":"tool","device":"pen","gesture":9}"#,
                8,
            ),
            (
                r#"{"type":"hover","xPx":1.0,"yPx":2.0,"device":"mouse"}"#,
                9,
            ),
            (r#"{"type":"hoverEnd"}"#, 10),
            (r#"{"type":"cameraOrbit","dxPx":3.0,"dyPx":-4.0}"#, 11),
            (r#"{"type":"cameraPan","dxPx":0.5,"dyPx":0.25}"#, 12),
            (
                r#"{"type":"cameraZoom","factor":1.25,"xPx":100.0,"yPx":200.0}"#,
                13,
            ),
            (r#"{"type":"cameraView","view":"back"}"#, 14),
            (r#"{"type":"applySize","size":42,"gesture":10}"#, 15),
            (r#"{"type":"highlightMeasurement","key":"hips"}"#, 16),
            (r#"{"type":"highlightMeasurement","key":null}"#, 17),
            (r#"{"type":"deleteSelection","gesture":11}"#, 18),
            (r#"{"type":"deselect"}"#, 19),
            (r#"{"type":"setAnchors","enabled":true}"#, 20),
            (r#"{"type":"selectPiece","id":4}"#, 21),
            (r#"{"type":"previewPrint","paper":"a0"}"#, 23),
            (r#"{"type":"previewPrint","paper":null}"#, 24),
            (r#"{"type":"exportPdf","paper":"a4","title":"Gonna"}"#, 25),
            (
                r#"{"type":"exportPdf","paper":"a0","title":null,"sizes":[42,44,46]}"#,
                26,
            ),
            (r#"{"type":"openExample","json":"{}"}"#, 28),
            (r#"{"type":"saveDocument"}"#, 29),
            (
                r#"{"type":"edit","edit":{"type":"setEase","mm":12.5},"gesture":6}"#,
                30,
            ),
            (r#"{"type":"traceReference","line":"waist"}"#, 31),
            (r#"{"type":"highlightReference","line":"hips"}"#, 32),
            (r#"{"type":"highlightReference","line":null}"#, 33),
            (r#"{"type":"drawSketch","json":"{}","gesture":12}"#, 34),
            (r#"{"type":"sewCentres","piece":2,"gesture":11}"#, 35),
        ];
        for (json, i) in cases {
            assert_eq!(serde_json::to_string(&all[i]).unwrap(), json);
            assert_eq!(serde_json::from_str::<Command>(json).unwrap(), all[i]);
        }
        assert_eq!(
            serde_json::to_string(&Command::SetMode { mode: Mode::Pieces }).unwrap(),
            r#"{"type":"setMode","mode":"pieces"}"#
        );
        let rename: Command = serde_json::from_str(
            r#"{"type":"edit","edit":{"type":"setPieceName","id":3,"name":"Davanti"},"gesture":4}"#,
        )
        .unwrap();
        assert_eq!(
            rename,
            Command::Edit {
                edit: Edit::SetPieceName {
                    id: crate::pieces::PieceId(3),
                    name: "Davanti".into(),
                },
                gesture: Some(GestureId(4)),
            }
        );
        let form: Command = serde_json::from_str(
            r#"{"type":"edit","edit":{"type":"setForm","amount":0},"gesture":4}"#,
        )
        .unwrap();
        assert_eq!(form, all[27]);
        assert_eq!(
            serde_json::to_string(&form).unwrap(),
            r#"{"type":"edit","edit":{"type":"setForm","amount":0.0},"gesture":4}"#
        );
        let no_gesture: Command = serde_json::from_str(
            r#"{"type":"edit","edit":{"type":"setMeasurement","key":"waist","valueMm":731.25},"gesture":null}"#,
        )
        .unwrap();
        assert_eq!(no_gesture, all[1]);
        // M5-T09: without `sizes`, the print of the body as it is.
        let plain: Command =
            serde_json::from_str(r#"{"type":"exportPdf","paper":"a0","title":null}"#).unwrap();
        assert_eq!(
            plain,
            Command::ExportPdf {
                paper: Paper::A0,
                title: None,
                sizes: Box::default(),
            }
        );
    }

    #[test]
    fn spread_target_json_shape() {
        let target = PatternTarget::Spread {
            edge: EdgeKey {
                piece: PieceId(2),
                curve: CurveId(5),
            },
            end: EdgeEnd::Last,
        };
        let json = r#"{"type":"spread","edge":{"piece":2,"curve":5},"end":"last"}"#;
        assert_eq!(serde_json::to_string(&target).unwrap(), json);
        assert_eq!(serde_json::from_str::<PatternTarget>(json).unwrap(), target);
        assert_eq!(
            target.edge(),
            Some(EdgeKey {
                piece: PieceId(2),
                curve: CurveId(5)
            })
        );
        let first = r#"{"type":"spread","edge":{"piece":2,"curve":5},"end":"first"}"#;
        assert!(serde_json::from_str::<PatternTarget>(first).is_ok());
        for bad in [
            r#"{"type":"spread","edge":{"piece":2,"curve":5}}"#,
            r#"{"type":"spread","edge":{"piece":2,"curve":5},"end":0}"#,
            r#"{"type":"spread","piece":2,"curve":5,"end":"last"}"#,
            r#"{"type":"spread","edge":{"piece":2,"curve":5},"end":"last","x":0}"#,
        ] {
            assert!(serde_json::from_str::<PatternTarget>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rejects_unknown_fields() {
        for json in [
            r#"{"type":"undo","extra":1}"#,
            r#"{"type":"redo","x":null}"#,
            r#"{"type":"setPerfOverlay","enabled":true,"extra":1}"#,
            r#"{"type":"cancelGesture","gesture":1,"extra":1}"#,
            r#"{"type":"endGesture","gesture":1,"extra":1}"#,
            r#"{"type":"edit","edit":{"type":"setMeasurement","key":"waist","valueMm":700},"gesture":null,"extra":1}"#,
            r#"{"type":"edit","edit":{"type":"setMeasurement","key":"waist","valueMm":700,"extra":1},"gesture":null}"#,
            r#"{"type":"unknown"}"#,
            r#"{"type":"setMeasurement","key":"waist","valueMm":700}"#,
            r#"{"type":"setMode","mode":"body","extra":1}"#,
            r#"{"type":"setMode","mode":"table"}"#,
            r#"{"type":"pointer","phase":"down","xPx":1,"yPx":2,"role":"tool","device":"pen","gesture":1,"pressure":0.5}"#,
            r#"{"type":"pointer","phase":"hold","xPx":1,"yPx":2,"role":"tool","device":"pen","gesture":1}"#,
            r#"{"type":"pointer","phase":"down","xPx":1,"yPx":2,"role":"zoom","device":"pen","gesture":1}"#,
            r#"{"type":"hover","xPx":1,"yPx":2,"device":"stylus"}"#,
            r#"{"type":"hoverEnd","extra":1}"#,
            r#"{"type":"cameraOrbit","dxPx":1,"dyPx":2,"dzPx":3}"#,
            r#"{"type":"cameraPan","dx_px":1,"dy_px":2}"#,
            r#"{"type":"cameraZoom","factor":1,"xPx":1,"yPx":2,"extra":1}"#,
            r#"{"type":"cameraView","view":"top"}"#,
            r#"{"type":"applySize","size":42,"gesture":1,"extra":1}"#,
            r#"{"type":"highlightMeasurement","key":"neck"}"#,
            r#"{"type":"deleteSelection","gesture":1,"extra":1}"#,
            r#"{"type":"deselect","extra":1}"#,
            r#"{"type":"setAnchors","enabled":true,"extra":1}"#,
            r#"{"type":"previewPrint","paper":"a3"}"#,
            r#"{"type":"exportPdf","paper":"a4","title":null,"pages":1}"#,
            r#"{"type":"exportPdf","paper":"a4Tiled","title":null}"#,
            r#"{"type":"traceReference","line":"waist","extra":1}"#,
            r#"{"type":"traceReference","line":"neck"}"#,
            r#"{"type":"drawSketch","json":"{}","gesture":1,"extra":1}"#,
            r#"{"type":"drawSketch","json":"{}"}"#,
        ] {
            assert!(serde_json::from_str::<Command>(json).is_err(), "{json}");
        }
    }

    #[test]
    fn rejects_null_and_missing_fields() {
        for json in [
            r#"{"type":"edit","edit":{"type":"setMeasurement","key":"waist","valueMm":null},"gesture":null}"#,
            r#"{"type":"edit","edit":{"type":"setMeasurement","key":"waist","valueMm":"700"},"gesture":null}"#,
            r#"{"type":"edit","edit":{"type":"setMeasurement","key":"waist","valueMm":1e999},"gesture":null}"#,
            r#"{"type":"cancelGesture","gesture":null}"#,
            r#"{"type":"cancelGesture","gesture":-1}"#,
            r#"{"type":"cancelGesture","gesture":1.5}"#,
            r#"{"type":"endGesture","gesture":null}"#,
            r#"{"type":"endGesture"}"#,
            r#"{"type":"setPerfOverlay","enabled":null}"#,
            r#"{"type":"setPerfOverlay"}"#,
            r#"{"type":"setMode","mode":null}"#,
            r#"{"type":"pointer","phase":"down","xPx":null,"yPx":2,"role":"tool","device":"pen","gesture":1}"#,
            r#"{"type":"pointer","phase":"down","xPx":1,"yPx":2,"role":"tool","device":"pen","gesture":null}"#,
            r#"{"type":"pointer","phase":"down","xPx":1,"yPx":2,"role":"tool","device":"pen"}"#,
            r#"{"type":"hover","xPx":1,"yPx":null,"device":"mouse"}"#,
            r#"{"type":"cameraOrbit","dxPx":1}"#,
            r#"{"type":"cameraPan","dxPx":null,"dyPx":1}"#,
            r#"{"type":"cameraZoom","factor":null,"xPx":1,"yPx":2}"#,
            r#"{"type":"cameraView","view":null}"#,
            r#"{"type":"applySize","size":-38,"gesture":1}"#,
            r#"{"type":"applySize","size":null,"gesture":1}"#,
            r#"{"type":"applySize","size":42}"#,
            r#"{"type":"deleteSelection","gesture":null}"#,
            r#"{"type":"setAnchors","enabled":null}"#,
            r#"{"type":"traceReference"}"#,
            r#"{"type":"traceReference","line":null}"#,
        ] {
            assert!(serde_json::from_str::<Command>(json).is_err(), "{json}");
        }
    }

    #[test]
    fn non_finite_floats() {
        // `1e39` is a finite JSON number that does not fit an `f32`.
        let parsed: Command =
            serde_json::from_str(r#"{"type":"cameraZoom","factor":1e39,"xPx":1,"yPx":2}"#).unwrap();
        assert!(!parsed.is_finite());
        for cmd in all_commands() {
            assert!(cmd.is_finite(), "{cmd:?}");
        }
        let bad = [
            Command::Pointer {
                phase: PointerPhase::Move,
                x_px: f32::NAN,
                y_px: 0.0,
                role: PointerRole::Orbit,
                device: PointerDevice::Touch,
                gesture: GestureId(1),
            },
            Command::Hover {
                x_px: 0.0,
                y_px: f32::INFINITY,
                device: PointerDevice::Pen,
            },
            Command::CameraOrbit {
                dx_px: f32::NEG_INFINITY,
                dy_px: 0.0,
            },
            Command::CameraPan {
                dx_px: 0.0,
                dy_px: f32::NAN,
            },
            Command::CameraZoom {
                factor: f32::NAN,
                x_px: 0.0,
                y_px: 0.0,
            },
            Command::CameraZoom {
                factor: 1.0,
                x_px: 0.0,
                y_px: f32::INFINITY,
            },
        ];
        for cmd in bad {
            assert!(!cmd.is_finite(), "{cmd:?}");
        }
    }

    #[test]
    fn ts_declaration_has_no_bigint() {
        let decl = Command::decl(&ts_rs::Config::new());
        assert!(decl.contains("\"type\": \"undo\""), "{decl}");
        assert!(decl.contains("\"type\": \"pointer\""), "{decl}");
        assert!(!decl.contains("bigint"), "{decl}");
    }
}
