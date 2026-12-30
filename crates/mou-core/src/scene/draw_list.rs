//! What the line pass draws (D25): segments in world space, in drawing order.
//!
//! Order, each over the previous one: the reference lines (thin and faint, in the lines mode
//! only), the ring of the measurement being touched, the reference the guide asks to trace
//! (every mode), the reference line a point snaps to (in
//! the snap colour, lines mode), the curves (the hovered one in the hover colour, those that do not cut in the
//! warning colour, D31), the selected curve (over a halo if it does not cut), the fringe under
//! the lines with a hem drop (D98), the nodes (in
//! the lines mode all of them, beside the table the ends of the lines and the hovered one; two
//! discs each, border and centre), the free ends of the lines that cut into a piece on the
//! table (every mode, D31, review M2-a m5), the points where a piece pulls too much (where the
//! lines are edited: a dart is drawn from there), the marks where the problems of
//! the curves are (every mode), the snap mark, the sliders of the zips (M8-T10, where the lines
//! are edited; the stretch each opens is a band under the curves).
//!
//! With the mirror on (D48) the renderer draws the list twice, the second time reflected
//! through `x = 0`, except its first [`DrawList::unmirrored`] segments: the reference lines
//! and the measurement ring, which are symmetric already and would only change opacity, and
//! the reference of the guide, one line of one side.
//! The zips are not reflected either, at the start and, for the sliders, at the end of the list
//! ([`DrawList::unmirrored_tail`]): of a side that is there twice only the left opens.
//! Everything between is drawn where it is and reflected: the reference line snapped to,
//! and the document, on the left half: curves, nodes, warning marks, the snap mark.
//!
//! The engine rebuilds the list only when something it shows changed (curves, body, mode,
//! highlight, selection, hover, snap, warnings) and bumps [`DrawList::revision`]; the frame
//! loop uploads it when the revision moves. Rebuilding reuses the vector: no allocation once
//! it has grown. A line that does not cut keeps its colour: it does not pulse, so the frame
//! loop stays idle (see `docs/DECISIONS.md`, M2-A coda).

use glam::Vec3A;
use mou_mesh::SurfacePoint;

use crate::command::Mode;
use crate::doc::Measurement;
use crate::lines::{CurveId, Lines, NodeId};
use crate::pieces::Edges;
use crate::refs::RefLineKey;
use crate::scene::body::{BodyScene, Polyline};
use crate::scene::curves::{CurveScene, DerivedCurve};
use crate::scene::pattern::{ZipLine, ZipLines};
use crate::scene::pieces::{CurveWarning, PieceScene};
use crate::theme;
use crate::update::SelectionView;

/// One segment `a`–`b`, mm, `width_px` CSS px wide, `color` linear RGB with straight alpha
/// (`Unorm8x4`); `a == b` is a disc. The layout of `mou_render::LineInstance`, 32 bytes: the
/// frame loop checks it at compile time.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LineSeg {
    pub a: [f32; 3],
    pub width_px: f32,
    pub b: [f32; 3],
    pub color: [u8; 4],
}

/// Bytes of a [`LineSeg`].
pub const LINE_SEG_BYTES: usize = 32;
const _: () = assert!(size_of::<LineSeg>() == LINE_SEG_BYTES);

impl LineSeg {
    /// Appends the segment to `out` as the GPU reads it: little-endian floats, then the
    /// colour bytes.
    pub fn write_le(&self, out: &mut Vec<u8>) {
        for f in self.a {
            out.extend_from_slice(&f.to_le_bytes());
        }
        out.extend_from_slice(&self.width_px.to_le_bytes());
        for f in self.b {
            out.extend_from_slice(&f.to_le_bytes());
        }
        out.extend_from_slice(&self.color);
    }
}

/// The view state the list depends on, besides the document and the scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawState {
    pub mode: Mode,
    /// Measurement whose ring is lit.
    pub highlight: Option<Measurement>,
    /// The reference the guide asks to trace, lit in every mode (M5-T01).
    pub guide: Option<RefLineKey>,
    pub selection: Option<SelectionView>,
    /// The node or curve under the hovering pointer (lines mode).
    pub hover: Option<HoverTarget>,
    /// Where the point of the line tool snaps, when it snaps to something with a name
    /// (lines mode).
    pub snap: Option<SnapMark>,
    /// [`PieceScene::warnings_revision`](crate::scene::PieceScene::warnings_revision): the
    /// curves that do not cut.
    pub warnings: u32,
    /// [`PatternScene::zip_revision`](crate::scene::PatternScene::zip_revision).
    pub zips: u32,
    /// [`PatternScene::tight_points`](crate::scene::PatternScene::tight_points).
    pub tight: u32,
}

/// A node, a curve or the slider of a zip under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoverTarget {
    Node(NodeId),
    Curve(CurveId),
    /// The slider of the zip along this line.
    Slider(CurveId),
}

/// The point a snap lands on, and the reference line it lies on if any.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapMark {
    /// Position on the body, mm.
    pub at: [f32; 3],
    pub line: Option<RefLineKey>,
}

/// The segments of the line pass, in drawing order. See the [module docs](self).
#[derive(Clone, Debug, Default)]
pub struct DrawList {
    pub segs: Vec<LineSeg>,
    /// The segments at the start of `segs` that are not reflected.
    unmirrored: u32,
    /// The segments at the end of `segs` that are not reflected.
    unmirrored_tail: u32,
    revision: u32,
}

/// The positions of the surface the line `id` runs on: that of its garment.
fn line_body<'a>(body: &'a BodyScene, curves: &CurveScene, id: CurveId) -> &'a [Vec3A] {
    body.positions_of(curves.get(id).map_or(0, DerivedCurve::garment))
}

impl DrawList {
    /// Grows by one (wrapping) at every [`DrawList::rebuild`].
    pub fn revision(&self) -> u32 {
        self.revision
    }

    /// The segments at the start of [`DrawList::segs`] the mirror does not reflect: the
    /// reference lines and the measurement ring, symmetric already
    /// (`Renderer::set_unmirrored_lines`).
    pub fn unmirrored(&self) -> u32 {
        self.unmirrored
    }

    /// The segments at the end of [`DrawList::segs`] the mirror does not reflect: the sliders
    /// of the zips (`Renderer::set_unmirrored_tail`).
    pub fn unmirrored_tail(&self) -> u32 {
        self.unmirrored_tail
    }

    /// The reference lit by the guide: a faint wide halo, the line over it.
    fn guide_reference(&mut self, line: Polyline<'_>) {
        let halo = theme::unorm(theme::GUIDE_REFERENCE, theme::GUIDE_HALO_ALPHA);
        self.polyline(line, theme::GUIDE_HALO_WIDTH_PX, halo);
        let colour = theme::unorm(theme::GUIDE_REFERENCE, 1.0);
        self.polyline(line, theme::GUIDE_REFERENCE_WIDTH_PX, colour);
    }

    /// The lines of the body itself: the references in the lines mode, the ring of a
    /// measurement touched, the reference of the guide.
    fn references(&mut self, body: &BodyScene, state: &DrawState) {
        if state.mode == Mode::Lines {
            let colour = theme::unorm(theme::REFERENCE, theme::REFERENCE_ALPHA);
            for key in RefLineKey::ALL {
                self.polyline(body.ref_line(key), theme::REFERENCE_WIDTH_PX, colour);
            }
        }
        if let Some(key) = state.highlight {
            let colour = theme::unorm(theme::REFERENCE, 1.0);
            self.polyline(body.measure_line(key), theme::HIGHLIGHT_WIDTH_PX, colour);
        }
        // The reference of the guide: one line of the body, never reflected (with the mirror
        // on, a left armhole stays on the left).
        if let Some(key) = state.guide {
            self.guide_reference(body.ref_line(key));
        }
    }

    /// Rewrites the list for the current body and curves; `pieces` says which curves do not
    /// cut ([`PieceScene::warnings`]) and which are hems ([`PieceScene::hems`]), whose drop in
    /// `edges` gives them a fringe. `zips` are the zips on the body, `tight` the points where the
    /// pieces pull too much.
    #[expect(clippy::too_many_arguments, reason = "one for each thing drawn")]
    pub fn rebuild(
        &mut self,
        lines: &Lines,
        edges: &Edges,
        body: &BodyScene,
        curves: &CurveScene,
        pieces: &PieceScene,
        zips: &ZipLines,
        tight: &[SurfacePoint],
        state: &DrawState,
    ) {
        let warnings = pieces.warnings();
        let _span = tracing::trace_span!("draw_list").entered();
        self.segs.clear();
        self.revision = self.revision.wrapping_add(1);
        // The nodes are drawn where the lines can be edited: the lines mode, and beside the
        // table, where they are moved and bent; the reference lines only in the lines mode.
        let editing = matches!(state.mode, Mode::Lines | Mode::Pattern);
        let drawing = state.mode == Mode::Lines;

        let snap = state.snap.filter(|_| editing);
        self.references(body, state);
        self.selected_centre(body, state.selection);
        self.zip_bands(zips, editing);
        // Up to here the body's own lines, symmetric: the mirror does not draw them twice.
        self.unmirrored = u32::try_from(self.segs.len()).unwrap_or(u32::MAX);
        // The reference line a point snaps to: reflected with the mirror, so that a line of
        // one half (a shoulder) snapped to through its reflection lights up under the pointer.
        if drawing && let Some(key) = snap.and_then(|s| s.line) {
            let colour = theme::unorm(theme::SNAP, 1.0);
            self.polyline(body.ref_line(key), theme::SNAP_LINE_WIDTH_PX, colour);
        }

        // A selected edge of a piece lights the line it runs along (D41).
        let selected_curve = match state.selection {
            Some(SelectionView::Curve { id, .. } | SelectionView::Edge { curve: id, .. }) => {
                Some(id)
            }
            _ => None,
        };
        let (hovered_curve, hovered_node) = match state.hover.filter(|_| editing) {
            Some(HoverTarget::Curve(id)) => (Some(id), None),
            Some(HoverTarget::Node(id)) => (None, Some(id)),
            Some(HoverTarget::Slider(_)) | None => (None, None),
        };
        self.curves(curves, warnings, selected_curve, hovered_curve);
        self.fringes(body, curves, edges, pieces);
        let ink = theme::unorm(theme::INK, 1.0);
        let hover = theme::unorm(theme::HOVER, 1.0);
        let accent = theme::unorm(theme::ACCENT, 1.0);

        if editing {
            let selected = |id: NodeId| match state.selection {
                Some(SelectionView::Node { id: node }) => node == id,
                Some(SelectionView::Curve { id: curve, .. }) => lines
                    .curve(curve)
                    .is_some_and(|curve| curve.nodes.contains(&id)),
                Some(
                    SelectionView::Piece { .. }
                    | SelectionView::Edge { .. }
                    | SelectionView::Centre { .. },
                )
                | None => false,
            };
            let centre = theme::unorm(theme::NODE_CENTER, 1.0);
            let topo = body.topology();
            let node = |list: &mut Self, id: NodeId, at| {
                let Some(p) = body.surface_point(at) else {
                    return;
                };
                // On the surface of its garment, where the lines of that garment are.
                let p = p.position(topo, body.positions_of(body.garment_of_node(id, at)));
                let (border, width) = if selected(id) {
                    (accent, theme::NODE_WIDTH_PX)
                } else if Some(id) == hovered_node {
                    (hover, theme::NODE_HOVER_WIDTH_PX)
                } else {
                    (ink, theme::NODE_WIDTH_PX)
                };
                list.disc(p, width, border);
                list.disc(p, theme::NODE_CENTER_WIDTH_PX, centre);
            };
            if drawing {
                for (&id, &at) in lines.node_ids().iter().zip(lines.node_anchors()) {
                    node(self, id, at);
                }
            } else {
                // Beside the table only the ends of the lines (corners, dart points), and the
                // node under the pointer: the nodes along a line hid the piece and its tint.
                // A line is bent by dragging the line itself.
                for curve in lines.curves().filter(|c| !c.is_closed()) {
                    for &id in [curve.nodes.first(), curve.nodes.last()]
                        .into_iter()
                        .flatten()
                    {
                        if let Some(at) = lines.node(id) {
                            node(self, id, at);
                        }
                    }
                }
                if let Some(id) = hovered_node
                    && let Some(at) = lines.node(id)
                {
                    node(self, id, at);
                }
            }
        }
        self.inner_cut_marks(body, curves, pieces);
        for &at in tight.iter().filter(|_| editing) {
            let on = body.positions_of(body.garment_of_point(at));
            self.warning_mark(at.position(body.topology(), on));
        }
        self.warning_marks(body, curves, warnings);
        if let Some(mark) = snap {
            let p = Vec3A::from(mark.at);
            self.disc(p, theme::SNAP_MARK_WIDTH_PX, theme::unorm(theme::SNAP, 1.0));
            self.disc(
                p,
                theme::SNAP_MARK_CENTER_WIDTH_PX,
                theme::unorm(theme::NODE_CENTER, 1.0),
            );
        }
        let shown = if editing { &zips.lines[..] } else { &[] };
        self.sliders(shown, state.hover);
    }

    /// The stretches that the zips open, under the lines.
    fn zip_bands(&mut self, zips: &ZipLines, editing: bool) {
        let colour = theme::unorm(theme::ZIP, 1.0);
        for zip in zips.lines.iter().filter(|_| editing) {
            let points = &zips.points[zip.points.clone()];
            let closed = false;
            self.polyline(Polyline { points, closed }, theme::ZIP_WIDTH_PX, colour);
        }
    }

    /// The centre of the body, if it is what is selected.
    fn selected_centre(&mut self, body: &BodyScene, selection: Option<SelectionView>) {
        let Some(SelectionView::Centre { curve }) = selection else {
            return;
        };
        let key = if curve == CurveId::CENTRE_FRONT {
            RefLineKey::CenterFront
        } else {
            RefLineKey::CenterBack
        };
        let accent = theme::unorm(theme::ACCENT, 1.0);
        self.polyline(body.ref_line(key), theme::SELECTED_WIDTH_PX, accent);
    }

    /// The sliders of `zips`, the last of the list.
    fn sliders(&mut self, zips: &[ZipLine], hover: Option<HoverTarget>) {
        let before = self.segs.len();
        let light = theme::unorm(theme::NODE_CENTER, 1.0);
        let colour = theme::unorm(theme::ZIP, 1.0);
        for zip in zips {
            let Some(at) = zip.slider else { continue };
            let width = if hover == Some(HoverTarget::Slider(zip.curve)) {
                theme::SLIDER_HOVER_WIDTH_PX
            } else {
                theme::SLIDER_WIDTH_PX
            };
            self.disc(at, theme::SLIDER_RING_WIDTH_PX, light);
            self.disc(at, width, colour);
            self.disc(at, theme::SLIDER_CENTER_WIDTH_PX, light);
        }
        self.unmirrored_tail = u32::try_from(self.segs.len() - before).unwrap_or(u32::MAX);
    }

    /// The curves, the selected one last: ink, hover colour, warning colour for those that do
    /// not cut.
    fn curves(
        &mut self,
        curves: &CurveScene,
        warnings: &[CurveWarning],
        selected: Option<CurveId>,
        hovered: Option<CurveId>,
    ) {
        let ink = theme::unorm(theme::INK, 1.0);
        let hover = theme::unorm(theme::HOVER, 1.0);
        let warning = theme::unorm(theme::WARNING, 1.0);
        // Both lists by increasing id: one pass.
        let mut warned = warnings.iter().peekable();
        let mut defective = |id: CurveId| {
            while warned.next_if(|w| w.id < id).is_some() {}
            warned.peek().is_some_and(|w| w.id == id)
        };
        for curve in curves.curves() {
            let bad = defective(curve.id());
            if Some(curve.id()) == selected {
                continue;
            }
            let (width, colour) = match (bad, Some(curve.id()) == hovered) {
                (true, true) => (theme::HOVER_WIDTH_PX, warning),
                (true, false) => (theme::WARNING_WIDTH_PX, warning),
                (false, true) => (theme::HOVER_WIDTH_PX, hover),
                (false, false) => (theme::LINE_WIDTH_PX, ink),
            };
            self.polyline(curve.polyline(), width, colour);
        }
        let accent = theme::unorm(theme::ACCENT, 1.0);
        if let Some(curve) = selected.and_then(|id| curves.get(id)) {
            if warnings.iter().any(|w| w.id == curve.id()) {
                self.polyline(curve.polyline(), theme::WARNING_SELECTED_HALO_PX, accent);
                self.polyline(curve.polyline(), theme::SELECTED_WIDTH_PX, warning);
            } else {
                self.polyline(curve.polyline(), theme::SELECTED_WIDTH_PX, accent);
            }
        }
    }

    /// The fringe under every line with a hem drop that is a hem of a piece on the table, as
    /// the pattern lengthens it (D98, M4-T34, review M4-c M1): strokes of
    /// [`theme::FRINGE_LENGTH_MM`] every [`theme::FRINGE_STEP_MM`] along the line, the first
    /// half a step from its start, each pointing down along the working surface and leaning
    /// out of it by [`theme::FRINGE_FLARE`]. Drawn as two segments, the lower one fainter.
    fn fringes(
        &mut self,
        body: &BodyScene,
        curves: &CurveScene,
        edges: &Edges,
        pieces: &PieceScene,
    ) {
        let surface = body.surface();
        let head = theme::unorm(theme::INK, theme::FRINGE_ALPHA);
        let tail = theme::unorm(theme::INK, theme::FRINGE_TAIL_ALPHA);
        let half = theme::FRINGE_LENGTH_MM * 0.5;
        for (id, mm) in edges.drops() {
            let hem = mm > 0.0 && pieces.is_hem(id);
            let Some(curve) = curves.get(id).filter(|_| hem) else {
                continue;
            };
            let line = curve.polyline();
            let path = &curve.path().path.points;
            let count = line.points.len();
            let segments = if line.closed && count > 2 {
                count
            } else {
                count.saturating_sub(1)
            };
            // The normal of the working surface at point `i` of the line; zero if unknown.
            let normal = |i: usize| {
                path.get(i)
                    .map_or(Vec3A::ZERO, |p| p.position(surface.topo, surface.normals))
            };
            let mut next = theme::FRINGE_STEP_MM * 0.5;
            for i in 0..segments {
                let j = (i + 1) % count;
                let (from, to) = (line.points[i], line.points[j]);
                let len = from.distance(to);
                if !len.is_finite() {
                    continue;
                }
                while next <= len {
                    let t = if len > 0.0 { next / len } else { 0.0 };
                    let at = from.lerp(to, t);
                    let dir = fall(normal(i).lerp(normal(j), t));
                    let mid = at + dir * half;
                    let end = at + dir * theme::FRINGE_LENGTH_MM;
                    self.segs.push(LineSeg {
                        a: at.to_array(),
                        width_px: theme::FRINGE_WIDTH_PX,
                        b: mid.to_array(),
                        color: head,
                    });
                    self.segs.push(LineSeg {
                        a: mid.to_array(),
                        width_px: theme::FRINGE_WIDTH_PX,
                        b: end.to_array(),
                        color: tail,
                    });
                    next += theme::FRINGE_STEP_MM;
                }
                next -= len;
            }
        }
    }

    /// The free end of every cut into a piece on the table ([`PieceScene::inner_cuts`]), on
    /// the current body: where the dart the cut makes on the pattern ends.
    fn inner_cut_marks(&mut self, body: &BodyScene, curves: &CurveScene, pieces: &PieceScene) {
        let colour = theme::unorm(theme::INNER_CUT_END, 1.0);
        let centre = theme::unorm(theme::NODE_CENTER, 1.0);
        for cut in pieces.inner_cuts() {
            let p = cut
                .at
                .position(body.topology(), line_body(body, curves, cut.curve));
            self.disc(p, theme::INNER_CUT_MARK_WIDTH_PX, colour);
            self.disc(p, theme::INNER_CUT_MARK_CENTER_WIDTH_PX, centre);
        }
    }

    /// Where the problems of the curves are, on the current body.
    fn warning_marks(&mut self, body: &BodyScene, curves: &CurveScene, warnings: &[CurveWarning]) {
        for (id, at) in warnings.iter().filter_map(|w| Some((w.id, w.at?))) {
            self.warning_mark(at.position(body.topology(), line_body(body, curves, id)));
        }
    }

    fn warning_mark(&mut self, p: Vec3A) {
        let centre = theme::unorm(theme::NODE_CENTER, 1.0);
        self.disc(
            p,
            theme::WARNING_MARK_WIDTH_PX,
            theme::unorm(theme::WARNING, 1.0),
        );
        self.disc(p, theme::WARNING_MARK_CENTER_WIDTH_PX, centre);
    }

    /// Writes every segment into `out` (cleared first) in the GPU layout.
    pub fn write_le(&self, out: &mut Vec<u8>) {
        out.clear();
        for seg in &self.segs {
            seg.write_le(out);
        }
    }

    fn polyline(&mut self, line: Polyline<'_>, width_px: f32, color: [u8; 4]) {
        let n = line.points.len();
        let segments = if line.closed && n > 2 {
            n
        } else {
            n.saturating_sub(1)
        };
        self.segs.extend((0..segments).map(|i| LineSeg {
            a: line.points[i].to_array(),
            width_px,
            b: line.points[(i + 1) % n].to_array(),
            color,
        }));
    }

    fn disc(&mut self, p: Vec3A, width_px: f32, color: [u8; 4]) {
        self.segs.push(LineSeg {
            a: p.to_array(),
            width_px,
            b: p.to_array(),
            color,
        });
    }
}

/// The direction of a stroke of the fringe where the working surface has the (interpolated,
/// not unit) normal `normal`: straight down with what of it enters the surface taken away,
/// then leaning out by [`theme::FRINGE_FLARE`]. Straight down where the normal is unknown or
/// the surface faces (nearly) straight up.
fn fall(normal: Vec3A) -> Vec3A {
    let down = Vec3A::NEG_Y;
    let n = normal.normalize_or_zero();
    let along = down - n * down.dot(n).min(0.0);
    let along = if along.length_squared() > 0.04 {
        along.normalize()
    } else {
        return down;
    };
    (along + n * theme::FRINGE_FLARE).normalize_or(down)
}
