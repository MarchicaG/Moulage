//! The straight waistband (M8-T15, `mou_pattern::band`) on garments of `tests/golden/` at the
//! nine sizes: as long as the waist is printed, read edge by edge from the table and not from
//! the rings, plus the overlap if the garment opens there; and at every notch the two edges of
//! the garment it names are at the same point of the body.
//!
//! - `gonna-piega`, `gonna-guidata`, `gonna-ruota`, `pantaloni`: the waist.
//! - `corpetto-piega`: its waist is a free border, open at the back.
//! - `gonna`: half a garment, the mirror off. Its border closes down the middle of the body:
//!   refused.
//! - `abito`: its waist is sewn to the skirt, so it is on no ring and has no band. What goes
//!   round the body are the neckline and the hem: checked in the same way.
//!
//! The table of the curves (`--nocapture`) is what `STAND_OFF_MAX` and `SHARP_MAX` are set on.

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use glam::DVec3;
use mou_core::{CurveId, Engine, PatternEdgeKind};
use mou_pattern::band::{
    BAND_OVERLAP_MM, BandError, BandInput, BandMark, BandOrigin, BandPiece, BandSpec, waistband,
};
use mou_pattern::outline::PatternPiece;
use mou_pattern::rings::{RingPiece, Rings, rings};
use mou_pattern::sheet::CentreSide;
use sim_garment::{Pieces, garment};

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

/// The band is as long as the printed waist to within this, mm.
const LENGTH_TOL_MM: f64 = 0.01;

/// The two edges at a notch are at one point of the body to within this, mm: the positions
/// are in f32, some of the centre snapped to the plane of the middle.
const POINT_TOL_MM: f64 = 0.01;

/// Which centre of the body every edge is on.
fn sides_of(engine: &Engine, pieces: &Pieces) -> Vec<Vec<Option<CentreSide>>> {
    let view = engine.scene().pattern.view();
    pieces
        .ids
        .iter()
        .map(|id| {
            let piece = view.pieces.iter().find(|p| p.id == *id).expect("a piece");
            piece
                .edges
                .iter()
                .map(|e| match e.centre {
                    Some(c) if c == CurveId::CENTRE_BACK => Some(CentreSide::Back),
                    Some(c) if c == CurveId::CENTRE_FRONT => Some(CentreSide::Front),
                    _ => None,
                })
                .collect()
        })
        .collect()
}

/// A garment at a size, with its rings.
struct Worn {
    engine: Engine,
    pieces: Pieces,
    sides: Vec<Vec<Option<CentreSide>>>,
}

impl Worn {
    fn new(name: &str, size: u32) -> Self {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/golden");
        let json = std::fs::read_to_string(format!("{root}/{name}/project.json"));
        let engine = garment(&json.expect("a file"), size);
        let pieces = Pieces::of(&engine);
        let sides = sides_of(&engine, &pieces);
        Self {
            engine,
            pieces,
            sides,
        }
    }

    /// The bands of all its rings, with the rings.
    fn bands(&self) -> (Rings, Vec<Result<BandPiece, BandError>>) {
        let pattern = &self.engine.scene().pattern;
        let sewn = self.pieces.sewn(&self.engine);
        let list: Vec<RingPiece<'_>> = sewn
            .iter()
            .map(|p| RingPiece {
                outline: p.outline,
                centre: p.centre,
                gather: p.gather,
                copy: p.copy,
            })
            .collect();
        let sides: Vec<&[_]> = self.sides.iter().map(Vec::as_slice).collect();
        let unopened: Vec<&PatternPiece> = self
            .pieces
            .ids
            .iter()
            .map(|id| pattern.hemmed(*id).expect("an outline"))
            .collect();
        let mut found = Rings::new();
        rings(pattern.seams(), &list, &mut found);
        let bands = (0..found.rings.len())
            .map(|ring| {
                let input = BandInput {
                    table: pattern.seams(),
                    pieces: &list,
                    sides: &sides,
                    unopened: &unopened,
                    rings: &found,
                    ring,
                };
                let mut band = BandPiece::new();
                waistband(&input, &BandSpec::default(), &mut band).map(|()| band)
            })
            .collect();
        (found, bands)
    }

    /// Twice the printed length of the free edges along the lines the ring runs along, read
    /// from the view: the two halves of the body.
    fn printed(&self, found: &Rings, ring: usize) -> f64 {
        let view = self.engine.scene().pattern.view();
        let edge = |piece: u32, edge: u32| {
            let id = self.pieces.ids[piece as usize];
            let piece = view.pieces.iter().find(|p| p.id == id).expect("a piece");
            &piece.edges[edge as usize]
        };
        let edges = found.edges_of(ring);
        let curves: Vec<_> = edges.iter().map(|e| edge(e.piece, e.edge).curve).collect();
        let on = |e: &&mou_core::PatternEdgeView| {
            e.kind == PatternEdgeKind::Free && curves.contains(&e.curve)
        };
        let all = view.pieces.iter().flat_map(|p| p.edges.iter());
        2.0 * all.filter(on).map(|e| e.len_mm).sum::<f64>()
    }

    /// The point of the body of a corner of the garment, as it is worn.
    fn on_body(&self, origin: &BandOrigin) -> DVec3 {
        let scene = self.engine.scene();
        let id = self.pieces.ids[origin.piece as usize];
        let outline = scene.pattern.opened(id).expect("an outline");
        let mesh = scene.pattern.mesh(id).expect("a mesh");
        let edge = &outline.edges[origin.edge as usize];
        let q = if origin.along_mm == 0.0 {
            edge.line.start
        } else {
            assert!((origin.along_mm - edge.len_mm).abs() < 1e-9, "a corner");
            edge.line.end - 1
        };
        let mut positions = Vec::new();
        mesh.positions(
            scene.body.topology(),
            scene.body.positions(),
            &mut positions,
        );
        let rim = outline.rim_at[q as usize] as usize % mesh.rim.len();
        let p = positions[mesh.rim[rim] as usize];
        if origin.place.across() {
            DVec3::new(-p.x, p.y, p.z)
        } else {
            p
        }
    }

    /// Checks a band and gives the points of the body at its notches.
    fn check(&self, what: &str, printed: f64, band: &BandPiece) -> Vec<DVec3> {
        let open = band.notches.first().map(|n| n.mark) == Some(BandMark::Opening);
        let overlap = if open { BAND_OVERLAP_MM } else { 0.0 };
        let off = band.len_mm() - printed - overlap;
        assert!(off.abs() < LENGTH_TOL_MM, "{what}: {off} mm from the waist");
        let parts: f64 = band.parts.iter().map(|p| p.len_mm).sum();
        assert!((parts - band.len_mm()).abs() < LENGTH_TOL_MM, "{what}");
        band.notches
            .iter()
            .filter(|n| n.mark != BandMark::Joint)
            .map(|n| {
                let [a, b] = n.origins.each_ref().map(|o| self.on_body(o));
                let apart = a.distance(b);
                assert!(apart < POINT_TOL_MM, "{what}: {n:?}, {apart} mm apart");
                a
            })
            .collect()
    }
}

#[test]
fn the_band_is_as_long_as_the_waist_at_every_size() {
    println!("| Garment | Size | Waist mm | Turning | Stand off | Sharpest |");
    println!("| --- | --- | --- | --- | --- | --- |");
    for name in [
        "gonna-piega",
        "gonna-guidata",
        "gonna-ruota",
        "pantaloni",
        "corpetto-piega",
    ] {
        for size in SIZES {
            let what = format!("{name} {size}");
            let worn = Worn::new(name, size);
            let (found, bands) = worn.bands();
            // The skirts: the shortest ring. The bodice: of the two that go round the body,
            // the longer, the other is the neckline.
            let longer = |a: &&(usize, &BandPiece), b: &&(usize, &BandPiece)| {
                a.1.ring_mm.total_cmp(&b.1.ring_mm)
            };
            let around: Vec<(usize, &BandPiece)> = bands
                .iter()
                .enumerate()
                .filter_map(|(ring, band)| Some((ring, band.as_ref().ok()?)))
                .collect();
            // The hem of a leg does not go round the body.
            let borders = if name == "pantaloni" { 1 } else { 2 };
            assert_eq!(around.len(), borders, "{what}");
            let bodice = name == "corpetto-piega";
            let (ring, band) = *if bodice {
                around.iter().max_by(longer)
            } else {
                around.iter().min_by(longer)
            }
            .expect("a waist");
            let points = worn.check(&what, worn.printed(&found, ring), band);
            println!(
                "| {name} | {size} | {:.2} | {:.3} | {:.4} | {:.3} |",
                band.ring_mm,
                band.curve.turning,
                band.stand_off(),
                band.curve.sharpest
            );
            assert!(!band.better_shaped(), "{what}: a straight band is right");
            assert_eq!(band.overlap_mm > 0.0, bodice, "{what}: only that is open");
            assert_eq!(band.parts.len(), 1, "{what}: it fits on a sheet");
            // Back, side, front, side, back; the body looks along +Z, its left is +X. With
            // the garment below the band, from behind to the right is its right side; the
            // bodice is above its waist, and seen upside down.
            let marks: Vec<_> = band.notches.iter().map(|n| n.mark).collect();
            assert_eq!(marks.len(), 5, "{what}: {marks:?}");
            assert_eq!(marks[2], BandMark::Centre(CentreSide::Front), "{what}");
            assert!(points[0].z < points[2].z, "{what}: from the back");
            let right = if bodice { 1.0 } else { -1.0 };
            assert!(
                right * points[1].x > 50.0 && right * points[3].x < -50.0,
                "{what}: {points:?}"
            );
        }
    }
}

#[test]
fn half_a_skirt_has_no_band() {
    for size in SIZES {
        let (found, bands) = Worn::new("gonna", size).bands();
        assert!(!bands.is_empty() && found.rings.iter().all(|r| r.closed));
        for band in bands {
            assert_eq!(band, Err(BandError::NotAround), "{size}");
        }
    }
}

#[test]
fn a_dress_has_no_band_at_its_waist() {
    for size in SIZES {
        let what = format!("abito {size}");
        let worn = Worn::new("abito", size);
        let (found, bands) = worn.bands();
        let mut around = Vec::new();
        for (ring, band) in bands.iter().enumerate() {
            match band {
                Ok(band) => {
                    worn.check(&what, worn.printed(&found, ring), band);
                    around.push(band);
                }
                Err(e) => assert_eq!(*e, BandError::NotAround, "{what}: an armhole"),
            }
        }
        // The neckline and the hem. The waist, 720 mm at the 44, is on neither.
        let [neck, hem] = around[..] else {
            panic!("{what}: {} borders round the body", around.len());
        };
        assert!(neck.ring_mm < 450.0 && hem.ring_mm > 2000.0, "{what}");
        assert!(neck.better_shaped(), "{what}: a neckline is not straight");
        println!(
            "{what}: neckline {:.3} {:.3}",
            neck.stand_off(),
            neck.curve.sharpest
        );
    }
}
