//! A document on the body as the simulation reads it (M4-T04): the pieces in the order of
//! the seam table with what `mou_sim::sew` wants to know of each, and each piece on the
//! working surface as `mou_sim::place` wants it.
//!
//! Shared by path by `tests/sim_place_golden.rs` and by the benchmark `sim/place_abito`
//! (`benches/benches/sim_place.rs`).

use glam::DVec3;
use mou_core::pieces::Copies;
use mou_core::scene::drape::blunt_breasts;
use mou_core::scene::lattice;
use mou_core::{Command, Engine, GestureId, Mode, PatternEdgeKind, PieceId};
use mou_pattern::outline::CentreKind;
use mou_sim::mesh::{Diagonals, GRAIN_UP, MeshInput, MeshWorkspace, STEP_MM, SimMesh, mesh_piece};
use mou_sim::place::{OFFSET_MM, PlaceInput};
use mou_sim::sdf::SdfGrid;
use mou_sim::sew::{EdgeCounts, SewPiece, edge_counts};

/// The document `json` opened on the body of `size`, its pattern settled.
pub fn garment(json: &str, size: u32) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.process();
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(9000),
    });
    engine.process();
    while engine.curves_pending() > 0 {
        engine.update_graph();
    }
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
    engine
}

/// The field of the skin of `engine` as the product has it (`scene::drape`), built in one go: the
/// points of the breasts are blunt in it (D203).
pub fn skin_field(engine: &Engine) -> SdfGrid {
    let body = &engine.scene().body;
    let mut field = SdfGrid::build(body.skin_positions(), body.topology().triangles());
    assert!(!field.is_empty());
    blunt_breasts(&mut field, body);
    field
}

/// The pieces of the table in the order of the seams, with what the outlines do not say.
pub struct Pieces {
    pub ids: Vec<PieceId>,
    /// Per piece and edge: what it is on the centre.
    pub centres: Vec<Vec<Option<CentreKind>>>,
    /// Per piece and edge: the ratio a free edge is gathered by, or 1.
    pub gathers: Vec<Vec<f64>>,
    /// Per piece: cut twice, the second mirrored.
    pub copies: Vec<bool>,
}

impl Pieces {
    pub fn of(engine: &Engine) -> Self {
        let pattern = &engine.scene().pattern;
        let view = pattern.view();
        let ids: Vec<PieceId> = pattern.seam_pieces().collect();
        assert_eq!(ids.len(), view.pieces.len(), "the pieces of the seams");
        let views: Vec<_> = ids
            .iter()
            .map(|id| {
                view.pieces
                    .iter()
                    .find(|piece| piece.id == *id)
                    .expect("a piece of the view")
            })
            .collect();
        let held = |id: PieceId, k: usize| {
            let mut own = view.elastic_edges.iter();
            own.any(|e| (e.piece, e.edge as usize) == (id, k))
        };
        Self {
            centres: views
                .iter()
                .map(|piece| {
                    piece
                        .edges
                        .iter()
                        .map(|e| match e.kind {
                            PatternEdgeKind::Fold => Some(CentreKind::Fold),
                            PatternEdgeKind::CentreSeam => Some(CentreKind::Seam),
                            PatternEdgeKind::CentreOpen => Some(CentreKind::Open),
                            _ => None,
                        })
                        .collect()
                })
                .collect(),
            gathers: views
                .iter()
                .map(|piece| {
                    piece
                        .edges
                        .iter()
                        .enumerate()
                        .map(|(k, e)| match (e.kind, e.gather) {
                            // An elastic stretches as far as its border.
                            (PatternEdgeKind::Free, Some(g)) if !held(piece.id, k) => {
                                g.from_mm / g.to_mm
                            }
                            _ => 1.0,
                        })
                        .collect()
                })
                .collect(),
            copies: views
                .iter()
                .map(|piece| piece.copies == Copies::MirroredPair)
                .collect(),
            ids,
        }
    }

    /// The pieces as the sewing reads them: their final outlines.
    pub fn sewn<'a>(&'a self, engine: &'a Engine) -> Vec<SewPiece<'a>> {
        let pattern = &engine.scene().pattern;
        (0..self.ids.len())
            .map(|i| SewPiece {
                outline: pattern.opened(self.ids[i]).expect("an outline"),
                centre: &self.centres[i],
                gather: &self.gathers[i],
                copy: self.copies[i],
            })
            .collect()
    }

    /// The cut of the lattice of every piece, as the product chooses it (D188): the two
    /// pieces of a long seam on the bias like a chessboard, the others all the same way.
    pub fn cuts(&self, engine: &Engine) -> Vec<Diagonals> {
        let pieces = self.sewn(engine);
        let mut cuts = Vec::new();
        lattice::cuts(
            |i| pieces.get(i).map(|piece| piece.outline),
            pieces.len(),
            &engine.scene().pattern.seams().seams,
            &mut cuts,
        );
        cuts
    }

    /// The simulation mesh of every piece, at the counts of the seams, each cut as the
    /// product cuts it ([`Pieces::cuts`]).
    pub fn meshes(&self, engine: &Engine, ws: &mut MeshWorkspace) -> Vec<SimMesh> {
        let cuts = self.cuts(engine);
        self.meshes_cut(engine, ws, STEP_MM, |i| cuts[i])
    }

    /// The same at another pitch or with the squares of every piece cut one way (the probes
    /// of M4-T07).
    pub fn meshes_with(
        &self,
        engine: &Engine,
        ws: &mut MeshWorkspace,
        step_mm: f64,
        diagonals: Diagonals,
    ) -> Vec<SimMesh> {
        self.meshes_cut(engine, ws, step_mm, |_| diagonals)
    }

    /// The same with the cut of piece `i` given by `cut(i)`.
    pub fn meshes_cut(
        &self,
        engine: &Engine,
        ws: &mut MeshWorkspace,
        step_mm: f64,
        cut: impl Fn(usize) -> Diagonals,
    ) -> Vec<SimMesh> {
        let pieces = self.sewn(engine);
        let mut counts = EdgeCounts::new();
        edge_counts(
            &pieces,
            &engine.scene().pattern.seams().seams,
            step_mm,
            &mut counts,
        );
        pieces
            .iter()
            .enumerate()
            .map(|(i, piece)| {
                let mut mesh = SimMesh::new();
                let input = MeshInput {
                    piece: piece.outline,
                    counts: counts.of(i),
                    centre: piece.centre,
                    grain: GRAIN_UP,
                    step_mm,
                    diagonals: cut(i),
                };
                mesh_piece(&input, ws, &mut mesh)
                    .unwrap_or_else(|e| panic!("{:?}: {e}", self.ids[i]));
                mesh
            })
            .collect()
    }
}

/// Every piece on the working surface: per piece, per vertex of its mesh on the body, the
/// position and the normal of the surface there.
pub struct OnBody {
    pub positions: Vec<Vec<DVec3>>,
    pub normals: Vec<Vec<DVec3>>,
}

impl OnBody {
    pub fn of(engine: &Engine, pieces: &Pieces) -> Self {
        let scene = engine.scene();
        let (pattern, body) = (&scene.pattern, &scene.body);
        let mut on_body = Self {
            positions: Vec::new(),
            normals: Vec::new(),
        };
        for &id in &pieces.ids {
            let piece = pattern.mesh(id).expect("a piece on the body");
            let (mut positions, mut normals) = (Vec::new(), Vec::new());
            piece.positions(body.topology(), body.positions(), &mut positions);
            // The normals are interpolated as the positions are.
            piece.positions(body.topology(), body.normals(), &mut normals);
            on_body.positions.push(positions);
            on_body.normals.push(normals);
        }
        on_body
    }

    /// What the placement of piece `i` reads.
    pub fn input<'a>(
        &'a self,
        engine: &'a Engine,
        pieces: &Pieces,
        meshes: &'a [SimMesh],
        i: usize,
    ) -> PlaceInput<'a> {
        let pattern = &engine.scene().pattern;
        let id = pieces.ids[i];
        PlaceInput {
            mesh: &meshes[i],
            outline: pattern.opened(id).expect("an outline"),
            base: pattern.outline(id).expect("a base outline"),
            piece: pattern.mesh(id).expect("a piece on the body"),
            flat: pattern.flat(id).expect("a flattening"),
            positions: &self.positions[i],
            normals: &self.normals[i],
            offset_mm: OFFSET_MM,
        }
    }
}
