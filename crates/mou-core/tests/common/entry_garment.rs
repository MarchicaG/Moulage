//! A document on the table as `mou_core::scene::entry` reads it (M8-T04). The file that includes
//! this one has `sim_garment` at its root.
//!
//! Shared by path by `tests/entry_golden.rs`, `tests/entry_rules.rs`, `tests/entry_no_alloc.rs`
//! and the benchmark `scene/entry_check`.

use glam::{DVec2, DVec3};
use mou_core::scene::bands::BandSet;
use mou_core::scene::entry::{Entry, EntryBody, EntryInput, EntryOpenings, EntryPiece, EntryWork};
use mou_core::{CurveId, Engine, FabricPreset};
use mou_mesh::body::zones::FaceZone;
use mou_mesh::body::{PassageWorkspace, TrunkGirths};
use mou_mesh::cut::CutMesh;
use mou_pattern::outline::PatternPiece;
use mou_pattern::piece::PieceMesh;
use mou_pattern::rings::{RingPiece, Rings, rings};
use mou_pattern::seams::SeamTable;
use mou_pattern::sheet::{CentreSide, PrintCentre};

use crate::sim_garment::Pieces;

#[derive(Clone)]
pub struct EntryPart {
    pub region: u32,
    pub mesh: PieceMesh,
    pub pos: Vec<DVec3>,
    pub uv: Vec<DVec2>,
    pub outline: PatternPiece,
    pub hemmed: PatternPiece,
    pub opened: PatternPiece,
    pub centre: Vec<Option<PrintCentre>>,
    pub gather: Vec<f64>,
    pub copy: bool,
}

/// Everything the check reads, owned.
#[derive(Clone)]
pub struct EntryGarment {
    pub body: EntryBody,
    pub trunk: TrunkGirths,
    pub zones: Vec<FaceZone>,
    pub cut: CutMesh,
    pub mirror: bool,
    pub parts: Vec<EntryPart>,
    pub seams: SeamTable,
    pub rings: Rings,
    pub bands: BandSet,
    pub knit: bool,
}

impl EntryGarment {
    /// The garment `engine` has on its table, settled.
    pub fn of(engine: &Engine) -> Self {
        let (pattern, body) = (&engine.scene().pattern, &engine.scene().body);
        let pieces = Pieces::of(engine);
        let parts = pieces
            .ids
            .iter()
            .enumerate()
            .map(|(i, &id)| {
                let mesh = pattern.mesh(id).expect("a mesh");
                let mut pos = Vec::new();
                mesh.positions(body.topology(), body.positions(), &mut pos);
                let centre = pieces.centres[i].iter().enumerate().map(|(e, kind)| {
                    let front = mesh
                        .arc_curves(e)
                        .any(|c| c.curve == CurveId::CENTRE_FRONT.0);
                    kind.map(|kind| PrintCentre {
                        kind,
                        side: if front {
                            CentreSide::Front
                        } else {
                            CentreSide::Back
                        },
                    })
                });
                EntryPart {
                    region: engine.scene().pieces.region(id).expect("a region"),
                    centre: centre.collect(),
                    mesh: mesh.clone(),
                    pos,
                    uv: pattern.flat(id).expect("a flattening").uv.clone(),
                    outline: pattern.outline(id).expect("an outline").clone(),
                    hemmed: pattern.hemmed(id).expect("an outline").clone(),
                    opened: pattern.opened(id).expect("an outline").clone(),
                    gather: pieces.gathers[i].clone(),
                    copy: pieces.copies[i],
                }
            })
            .collect();
        let mut trunk = TrunkGirths::default();
        trunk.measure(
            body.asset(),
            body.skin_positions(),
            &mut PassageWorkspace::default(),
        );
        let mut garment = Self {
            trunk,
            body: EntryBody::of(body, &mut PassageWorkspace::default()).expect("a body"),
            zones: body.asset().zones.clone(),
            cut: engine.scene().pieces.mesh().expect("a cut").clone(),
            mirror: engine.document().symmetry,
            parts,
            seams: pattern.seams().clone(),
            rings: Rings::new(),
            bands: pattern.bands().clone(),
            knit: engine.document().fabric == FabricPreset::Jersey,
        };
        garment.find_rings();
        garment
    }

    /// Reads the rings again: after an outline has changed.
    pub fn find_rings(&mut self) {
        let centres: Vec<Vec<_>> = self
            .parts
            .iter()
            .map(|p| p.centre.iter().map(|c| c.map(|c| c.kind)).collect())
            .collect();
        let list: Vec<RingPiece<'_>> = self
            .parts
            .iter()
            .zip(&centres)
            .map(|(part, centre)| RingPiece {
                outline: &part.opened,
                centre,
                gather: &part.gather,
                copy: part.copy,
            })
            .collect();
        rings(&self.seams, &list, &mut self.rings);
    }

    pub fn pieces(&self) -> Vec<EntryPiece<'_>> {
        self.parts
            .iter()
            .map(|part| EntryPiece {
                region: part.region,
                mesh: &part.mesh,
                pos: &part.pos,
                uv: &part.uv,
                outline: &part.outline,
                hemmed: &part.hemmed,
                opened: &part.opened,
                centre: &part.centre,
                gather: &part.gather,
            })
            .collect()
    }

    pub fn input<'a>(
        &'a self,
        pieces: &'a [EntryPiece<'a>],
        openings: &'a EntryOpenings,
    ) -> EntryInput<'a> {
        EntryInput {
            body: &self.body,
            trunk: &self.trunk,
            zones: &self.zones,
            cut: &self.cut,
            mirror: self.mirror,
            pieces,
            seams: &self.seams,
            rings: &self.rings,
            bands: &self.bands,
            openings,
            knit: self.knit,
        }
    }

    /// The openings the garment has on the table: its open centres, and the closures chosen or
    /// the opening found by itself.
    pub fn worn(&self, engine: &Engine) -> EntryOpenings {
        let pattern = &engine.scene().pattern;
        let mut openings = EntryOpenings::default();
        let pieces = self.pieces();
        openings.push_open_centres(&pieces, false);
        if pattern.closures().chosen() {
            openings.push_closures(pattern.closures());
        } else {
            openings.push_found(pattern.openings(), &self.seams, &pieces);
        }
        openings
    }

    pub fn check(&self, openings: &EntryOpenings) -> Entry {
        let pieces = self.pieces();
        mou_core::scene::entry::check(&self.input(&pieces, openings), &mut EntryWork::default())
    }
}
