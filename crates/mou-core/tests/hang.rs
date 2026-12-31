//! Which garments hang from the waist (`scene::hang`, `docs/plans/M8-agio-vita.md`, T3): read
//! from the lines and the pieces of the document alone, before anything of the scene.
//!
//! - The reference garments and the examples: the skirts and the trousers do, the bodices, the
//!   dresses and the jumpsuit do not, whatever the size, the form and the ease.
//! - Garments drawn here at a height and an angle of the neutral body: what makes the answer
//!   change, and what must not.
//! - In a gesture the answer waits.
//! - Garments apart in one document: each is read by itself, and a dress with a seam at the waist
//!   is one.
#![allow(clippy::cast_precision_loss)]

use mou_core::scene::hang::{APART_MM, Hang, Under};
use mou_core::{
    Anchor, Command, Copies, CurveId, CurveKind, Dirty, Document, Edit, Engine, GestureId, NodeId,
    Paper, PieceId,
};
use mou_mesh::body::zones::FaceZone;
use mou_mesh::body::{BodyAsset, HoldAt, LandmarkKey, RefLineKey, SIZES_IT};
use mou_mesh::{FaceId, SurfacePoint};

fn asset() -> BodyAsset {
    let bytes =
        mou_core::assets::base_body(mou_core::Document::default().avatar.base).expect("built in");
    BodyAsset::decode(bytes).expect("valid")
}

/// The garments of `doc` under another and apart from it.
fn under(asset: &BodyAsset, doc: &Document) -> Vec<Under> {
    let mut hang = Hang::new(asset);
    hang.update(asset, doc, false);
    hang.under().to_vec()
}

fn golden(name: &str, file: &str) -> Option<Document> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join(file);
    let json = std::fs::read_to_string(path).ok()?;
    Some(serde_json::from_str(&json).expect("a document"))
}

#[test]
fn the_reference_garments() {
    let asset = asset();
    let mut hang = Hang::new(&asset);
    for (name, wanted) in [
        ("gonna", true),
        ("gonna-guidata", true),
        ("gonna-piega", true),
        ("gonna-ruota", true),
        ("pantaloni", true),
        ("corpetto", false),
        ("corpetto-piega", false),
        ("corpetto-manica", false),
        ("corpetto-manica-lunga", false),
        ("abito", false),
        ("abito-lungo", false),
        ("abito-monospalla", true),
        ("tuta", false),
    ] {
        let documents = ["project.json", "esempio.json"].map(|file| golden(name, file));
        assert!(documents[0].is_some(), "{name}");
        for mut doc in documents.into_iter().flatten() {
            assert_eq!(hang.read(&asset, &doc).is_some(), wanted, "{name}");
            assert_eq!(under(&asset, &doc), [], "{name}: one garment");
            for row in &SIZES_IT {
                for (key, mm) in row.entries() {
                    let key = mou_core::Measurement::from_mesh(key);
                    doc.apply(&Edit::SetMeasurement { key, value_mm: mm })
                        .expect("a size");
                }
                for mm in [0.0, 5.0, 20.0] {
                    doc.apply(&Edit::SetEase { mm }).expect("an ease");
                    assert_eq!(
                        hang.read(&asset, &doc).is_some(),
                        wanted,
                        "{name} {}",
                        row.size
                    );
                }
            }
        }
    }
    assert!(
        hang.read(&asset, &Document::new_project()).is_none(),
        "no garment"
    );
}

/// A garment drawn on the neutral body.
struct Drawn {
    asset: BodyAsset,
    doc: Document,
    waist: f32,
    bust: f32,
    hips: f32,
    axis_z: f32,
}

impl Drawn {
    fn new(symmetry: bool) -> Self {
        let asset = asset();
        let mean = |key| {
            let ring = asset.refs.line(key).expect("a ring");
            let mut points = Vec::new();
            ring.positions(&asset.topology, &asset.neutral, &mut points);
            let sum = points
                .iter()
                .fold([0.0; 2], |s, p| [s[0] + p.y, s[1] + p.z]);
            sum.map(|v| v / points.len() as f32)
        };
        let [waist, axis_z] = mean(RefLineKey::Waist);
        let (bust, hips) = (mean(RefLineKey::Bust)[0], mean(RefLineKey::Hips)[0]);
        let mut doc = Document::new_project();
        doc.symmetry = symmetry;
        Self {
            asset,
            doc,
            waist,
            bust,
            hips,
            axis_z,
        }
    }

    /// The middle of the face of the trunk or of a leg nearest to `degrees` from the centre
    /// front and `height`; for 0 and 180 the nearest vertex of the middle.
    fn at(&self, degrees: f32, height: f32) -> Anchor {
        let topo = &self.asset.topology;
        let wanted = degrees.to_radians();
        let middle = degrees.abs() < 0.1 || degrees.abs() > 179.9;
        let mut best = (f32::MAX, None);
        for f in 0..topo.face_count() {
            let face = FaceId(f);
            if self.asset.zones[face.index()] != FaceZone::NONE {
                continue;
            }
            let uvs: &[[f32; 2]] = if middle {
                &[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]
            } else {
                &[[0.3, 0.3]]
            };
            for &uv in uvs {
                let point = SurfacePoint::new(face, uv).expect("in the face");
                let p = point.position(topo, &self.asset.neutral);
                if middle && p.x.abs() > 1e-3 {
                    continue;
                }
                let turn =
                    (p.x.atan2(p.z - self.axis_z) - wanted).rem_euclid(std::f32::consts::TAU);
                let turn = turn.min(std::f32::consts::TAU - turn) * 130.0;
                let far = turn.hypot(p.y - height);
                if far < best.0 {
                    best = (
                        far,
                        Some(Anchor {
                            face: f,
                            u: uv[0],
                            v: uv[1],
                        }),
                    );
                }
            }
        }
        assert!(best.0 < 30.0, "{degrees} {height}: {} mm away", best.0);
        best.1.expect("a face")
    }

    fn node(&mut self, degrees: f32, height: f32) -> NodeId {
        let at = self.at(degrees, height);
        self.node_at(at)
    }

    fn node_at(&mut self, at: Anchor) -> NodeId {
        let id = NodeId(self.doc.lines.max_node_id().map_or(0, |id| id.0 + 1));
        self.doc.apply(&Edit::AddNode { id, at }).expect("a node");
        id
    }

    fn curve(&mut self, nodes: Vec<NodeId>) -> CurveId {
        let id = CurveId(self.doc.lines.max_curve_id().map_or(0, |id| id.0 + 1));
        let kind = CurveKind::Spline;
        self.doc
            .apply(&Edit::AddCurve { id, kind, nodes })
            .expect("a curve");
        id
    }

    /// A line through `degrees` at one height.
    fn line(&mut self, degrees: &[f32], height: f32) -> Vec<NodeId> {
        let nodes: Vec<_> = degrees.iter().map(|&d| self.node(d, height)).collect();
        self.curve(nodes.clone());
        nodes
    }

    fn piece_at(&mut self, seed: Anchor) -> PieceId {
        let id = PieceId(self.doc.pieces.max_id().map_or(0, |id| id.0 + 1));
        let name = Box::new(format!("Pezzo {}", id.0));
        self.doc
            .apply(&Edit::AddPiece { id, seed, name })
            .expect("a piece");
        id
    }

    fn piece(&mut self, degrees: f32, height: f32) -> PieceId {
        let seed = self.at(degrees, height);
        self.piece_at(seed)
    }

    fn hangs(&self) -> bool {
        self.drop().is_some()
    }

    /// How low the waist it hangs from is.
    fn drop(&self) -> Option<f32> {
        match self.hangs_at() {
            Some(HoldAt::Waist(drop)) => Some(drop),
            _ => None,
        }
    }

    fn hangs_at(&self) -> Option<HoldAt> {
        Hang::new(&self.asset).read(&self.asset, &self.doc)
    }

    /// The garments under another and apart from it, from the lowest.
    fn under(&self) -> Vec<Under> {
        under(&self.asset, &self.doc)
    }
}

const HALF: [f32; 5] = [0.0, 45.0, 90.0, 135.0, 180.0];

/// A skirt drawn with the mirror: a waist at `height`, front and back.
fn skirt(height: f32) -> Drawn {
    let mut d = Drawn::new(true);
    d.line(&HALF, height);
    let under = d.hips - 40.0;
    d.piece(40.0, under);
    d.piece(140.0, under);
    d
}

#[test]
fn the_top_is_nearer_to_the_waist_than_to_the_bust() {
    let d = Drawn::new(true);
    let (waist, bust, hips) = (d.waist, d.bust, d.hips);
    let between = |t: f32| waist + t * (bust - waist);
    for (height, wanted) in [
        (waist, true),
        (between(0.3), true),
        (f32::midpoint(waist, hips), true),
        (between(0.7), false),
        // A top without straps.
        (bust, false),
    ] {
        assert_eq!(skirt(height).hangs(), wanted, "{height}");
    }
}

#[test]
fn no_piece_above_and_a_line_all_round() {
    // The lines alone, then the pieces.
    let mut d = Drawn::new(true);
    d.line(&HALF, d.waist);
    assert!(!d.hangs(), "lines without a piece");
    d.piece(40.0, d.hips);
    assert!(d.hangs());
    // A bodice over the skirt, or a sleeve, which hangs lower than the waist.
    let above = d.piece(40.0, d.bust);
    assert!(!d.hangs(), "a bodice");
    d.doc
        .apply(&Edit::RemovePiece { id: above })
        .expect("removed");
    assert!(d.hangs());
    let arm = d.asset.zones.iter().position(|z| *z == FaceZone::ARM);
    let face = u32::try_from(arm.expect("an arm")).expect("a face");
    d.piece_at(Anchor {
        face,
        u: 0.3,
        v: 0.3,
    });
    assert!(!d.hangs(), "a sleeve");

    // A line that stops at the side.
    let mut d = Drawn::new(true);
    d.line(&HALF[..4], d.waist);
    d.piece(40.0, d.hips);
    assert!(!d.hangs(), "not to the centre back");
}

#[test]
fn a_waist_of_two_lines_and_a_yoke() {
    // Front and back drawn apart, joined at the side.
    let mut d = Drawn::new(true);
    let front = d.line(&HALF[..3], d.waist);
    d.piece(40.0, d.hips);
    d.piece(140.0, d.hips);
    let back = [135.0, 180.0].map(|a| d.node(a, d.waist));
    let apart = d.curve(back.to_vec());
    assert!(!d.hangs(), "not joined");
    d.doc
        .apply(&Edit::RemoveCurve { id: apart })
        .expect("removed");
    d.curve(vec![front[2], back[0], back[1]]);
    assert!(d.hangs(), "joined at the side");

    // A yoke: a second line all round, with a piece between the two.
    let low = f32::midpoint(d.waist, d.hips);
    d.line(&HALF, low);
    assert!(d.hangs(), "a line across");
    d.piece(60.0, f32::midpoint(d.waist, low));
    assert!(d.hangs(), "the yoke");
}

#[test]
fn drawn_whole_or_by_halves_without_the_mirror() {
    let round = [0.0, 60.0, 120.0, 180.0, -120.0, -60.0];
    let mut d = Drawn::new(false);
    let mut nodes: Vec<_> = round.iter().map(|&a| d.node(a, d.waist)).collect();
    nodes.push(nodes[0]);
    let ring = d.curve(nodes.clone());
    d.piece(40.0, d.hips);
    d.piece(-140.0, d.hips);
    assert!(d.hangs(), "a ring");
    d.doc
        .apply(&Edit::RemoveCurve { id: ring })
        .expect("removed");
    d.curve(nodes[..6].to_vec());
    assert!(!d.hangs(), "open for a sixth");

    // Half a garment, its pieces cut twice.
    let mut d = Drawn::new(false);
    d.line(&HALF, d.waist);
    let id = d.piece(40.0, d.hips);
    assert!(!d.hangs(), "a piece cut once");
    let copies = Copies::MirroredPair;
    d.doc
        .apply(&Edit::SetPieceCopies { id, copies })
        .expect("copies");
    assert!(d.hangs(), "cut twice");

    // A loop on one side of the body does not go round it.
    let mut d = Drawn::new(false);
    let (up, down) = (d.waist, d.hips);
    let mut nodes = [(30.0, up), (100.0, up), (100.0, down), (30.0, down)]
        .map(|(a, h)| d.node(a, h))
        .to_vec();
    nodes.push(nodes[0]);
    d.curve(nodes);
    d.piece(60.0, f32::midpoint(up, down));
    assert!(!d.hangs(), "a patch");
}

#[test]
fn the_answer_waits_for_the_end_of_a_gesture() {
    let mut d = skirt(Drawn::new(true).waist);
    let mut hang = Hang::new(&d.asset);
    assert!(hang.update(&d.asset, &d.doc, false));
    assert!(hang.hold_at().is_some());
    // The waist dragged up to the bust.
    let ids = d.doc.lines.node_ids().to_vec();
    for (degrees, id) in HALF.into_iter().zip(ids) {
        let at = d.at(degrees, d.bust);
        let moved = d.doc.apply(&Edit::MoveNode { id, at }).expect("moved");
        hang.note(moved.expect("a change").dirty);
        assert!(!hang.update(&d.asset, &d.doc, true), "in the gesture");
        assert!(hang.hold_at().is_some());
    }
    assert!(hang.update(&d.asset, &d.doc, false), "at its end");
    assert!(!matches!(hang.hold_at(), Some(HoldAt::Waist(_))));
    assert!(!hang.update(&d.asset, &d.doc, false), "once");
    // Another document is another garment, in a gesture too.
    let other = skirt(d.waist).doc;
    hang.note(Dirty::ALL);
    assert!(hang.update(&d.asset, &other, true));
}

/// A waist is judged whole, by its mean height: a peak over the middle between the waist and the
/// bust, or a point of it one millimetre over, takes nothing away; a top cut low at the back is
/// still a top.
#[test]
fn a_waist_with_a_peak_and_a_top_with_a_low_back() {
    let line = |heights: [f32; 5]| {
        let mut d = Drawn::new(true);
        let nodes = HALF.iter().zip(heights).map(|(&a, h)| d.node(a, h));
        let nodes: Vec<_> = nodes.collect();
        d.curve(nodes);
        d.piece(40.0, d.hips);
        d.piece(140.0, d.hips);
        d
    };
    let d = Drawn::new(true);
    let (waist, bust) = (d.waist, d.bust);
    let over = f32::midpoint(waist, bust) + 25.0;
    let peak = line([over, waist, waist, waist, waist]);
    assert_eq!(peak.drop().map(|d| d < 0.1), Some(true), "a peak in front");
    let all_but_one = line([over, over - 40.0, over - 40.0, over - 40.0, over - 40.0]);
    assert_eq!(all_but_one.drop(), Some(0.0), "one node over the middle");
    assert!(
        !line([bust, bust, bust, bust - 40.0, waist]).hangs(),
        "a low back"
    );
}

/// How low the garment starts goes with the answer; the line that counts is the top of the
/// garment, not one left above it nor one across it.
#[test]
fn how_low_it_starts() {
    let d = Drawn::new(true);
    let (waist, hips) = (d.waist, d.hips);
    let at = |mm: f32| skirt(waist - mm).drop().expect("a skirt");
    assert!(at(-30.0) == 0.0 && at(0.0) < 0.1);
    let (low, lower) = (at(30.0), at(90.0));
    let share = |mm: f32| mm / (waist - hips);
    assert!((low - share(30.0)).abs() < 0.12, "{low}");
    assert!((lower - share(90.0)).abs() < 0.12, "{lower}");

    // The waist of the body, traced and left there, over a skirt that starts 60 mm lower.
    let mut d = skirt(waist - 60.0);
    let alone = d.drop();
    d.line(&HALF, waist);
    assert_eq!(d.drop(), alone, "a line left above");
    // A yoke in front: its lower line meets the waist at the side.
    let mut d = skirt(waist);
    let alone = d.drop();
    let side = d.doc.lines.node_ids()[2];
    let front = [0.0, 45.0].map(|a| d.node(a, waist - 60.0));
    d.curve(vec![front[0], front[1], side]);
    d.piece(20.0, waist - 30.0);
    assert_eq!(d.drop(), alone, "a yoke");
}

/// A garment without straps hangs from the bust: a rim round the trunk under the arms, straight or
/// with a sweetheart neckline, with a seam at the waist or not. One whose top goes up to the
/// shoulder on both sides does not, nor does one with a sleeve.
#[test]
fn a_rim_without_straps() {
    let top = |heights: [f32; 5]| {
        let mut d = Drawn::new(true);
        let nodes = HALF.iter().zip(heights).map(|(&a, h)| d.node(a, h));
        let nodes: Vec<_> = nodes.collect();
        d.curve(nodes);
        d.piece(40.0, d.waist + 20.0);
        d.piece(140.0, d.waist + 20.0);
        d
    };
    let d = Drawn::new(true);
    let (bust, waist) = (d.bust, d.waist);
    let drop = |d: &Drawn| match d.hangs_at() {
        Some(HoldAt::Bust(drop)) => Some(drop),
        _ => None,
    };
    let near = |found: Option<f32>, mm: f32| {
        let wanted = mm / (bust - waist);
        found.is_some_and(|drop| (drop - wanted).abs() < 0.12)
    };
    let over = bust + 25.0;
    let mut straight = top([over; 5]);
    assert_eq!(drop(&straight), Some(0.0));
    let sweetheart = top([bust, bust + 45.0, bust + 10.0, bust, bust]);
    assert!(near(drop(&sweetheart), 0.0), "{:?}", sweetheart.hangs_at());
    let low_back = top([over, over, over, bust - 40.0, bust - 40.0]);
    assert!(near(drop(&low_back), 40.0), "{:?}", low_back.hangs_at());

    // A dress: a seam at the waist and a skirt under it.
    straight.line(&HALF, waist);
    straight.piece(40.0, d.hips);
    assert_eq!(drop(&straight), Some(0.0), "a dress");
    let arm = d.asset.zones.iter().position(|z| *z == FaceZone::ARM);
    let face = u32::try_from(arm.expect("an arm")).expect("a face");
    straight.piece_at(Anchor {
        face,
        u: 0.3,
        v: 0.3,
    });
    assert_eq!(straight.hangs_at(), None, "a sleeve");

    // The rim up to the shoulder at the side.
    let refs = &d.asset.refs;
    let shoulder = refs.landmark(LandmarkKey::ShoulderL).expect("a shoulder");
    let mut straps = Drawn::new(true);
    let [front, back] = [0.0, 180.0].map(|a| straps.node(a, over));
    let up = straps.node_at(Anchor {
        face: shoulder.face.0,
        u: shoulder.uv[0],
        v: shoulder.uv[1],
    });
    straps.curve(vec![front, up, back]);
    straps.piece(40.0, waist + 20.0);
    assert_eq!(straps.hangs_at(), None, "straps");
}

/// A garment over one shoulder is held at the bust, its rim being bare on the other side. One with
/// two straps is not, nor one tied round the neck, whose top is as high on both sides.
#[test]
fn one_shoulder_alone() {
    let top = |high: &[(f32, bool)]| {
        let mut d = Drawn::new(false);
        let (over, waist) = (d.bust + 25.0, d.waist);
        let refs = &d.asset.refs;
        let [left, right] = [LandmarkKey::ShoulderL, LandmarkKey::ShoulderR].map(|key| {
            let at = refs.landmark(key).expect("a shoulder");
            Anchor {
                face: at.face.0,
                u: at.uv[0],
                v: at.uv[1],
            }
        });
        let mut nodes: Vec<NodeId> = high
            .iter()
            .map(|&(angle, up)| match (up, angle > 0.0) {
                (false, _) => d.node(angle, over),
                (true, true) => d.node_at(left),
                (true, false) => d.node_at(right),
            })
            .collect();
        nodes.push(nodes[0]);
        d.curve(nodes);
        for angle in [20.0, 160.0] {
            d.piece(angle, waist + 20.0);
        }
        d.hangs_at()
    };
    let round = |left, right| [(0.0, false), (90.0, left), (180.0, false), (-90.0, right)];
    for (left, right) in [(true, false), (false, true)] {
        let at = top(&round(left, right));
        assert_eq!(at, Some(HoldAt::Bust(0.0)), "{left} {right}");
    }
    assert_eq!(top(&round(false, false)), Some(HoldAt::Bust(0.0)));
    assert_eq!(top(&round(true, true)), None, "two straps");

    // Round the neck: high at the centre behind, bare at both sides.
    let mut halter = Drawn::new(false);
    let refs = &halter.asset.refs;
    let nape = refs.landmark(LandmarkKey::NeckBack).expect("a nape");
    let nape = Anchor {
        face: nape.face.0,
        u: nape.uv[0],
        v: nape.uv[1],
    };
    let (over, waist) = (halter.bust + 25.0, halter.waist);
    let [front, left, right] = [0.0, 90.0, -90.0].map(|a| halter.node(a, over));
    let nape = halter.node_at(nape);
    halter.curve(vec![front, left, nape, right, front]);
    for angle in [20.0, 160.0] {
        halter.piece(angle, waist + 20.0);
    }
    assert_eq!(halter.hangs_at(), None, "round the neck");
}

/// A skirt and a top apart in one document are two garments: the skirt hangs from the waist as it
/// does alone, the top is read as before. A strip of the trunk without pieces parts them, between
/// two lines all round.
#[test]
fn a_skirt_under_a_top_apart_is_a_garment_of_its_own() {
    let mut d = skirt(Drawn::new(true).waist);
    let alone = d.hangs_at();
    assert!(matches!(alone, Some(HoldAt::Waist(_))) && d.under().is_empty());
    let hem = f32::midpoint(d.waist, d.bust);
    d.line(&HALF, hem);
    assert_eq!((d.hangs_at(), d.under()), (alone, vec![]), "a hem, no top");
    // A top with nothing all round over it: it hangs from the shoulders.
    d.piece(40.0, d.bust);
    assert_eq!(d.hangs_at(), None, "the top");
    let [skirt] = d.under()[..] else {
        panic!("a skirt under the top: {:?}", d.under())
    };
    assert_eq!(skirt.hold, alone, "the skirt, as alone");
    assert!((skirt.top - d.waist).abs() < 20.0 && (skirt.above - hem).abs() < 20.0);
    assert!(skirt.above - skirt.top >= APART_MM, "{skirt:?}");
    // A sleeve is of the top.
    let arm = d.asset.zones.iter().position(|z| *z == FaceZone::ARM);
    let face = u32::try_from(arm.expect("an arm")).expect("a face");
    let mut sleeved = skirt_under(hem);
    sleeved.piece(40.0, sleeved.bust);
    sleeved.piece_at(Anchor {
        face,
        u: 0.3,
        v: 0.3,
    });
    assert_eq!((sleeved.hangs_at(), sleeved.under()), (None, vec![skirt]));

    // Without straps the top hangs from the bust, the skirt from the waist all the same.
    let mut strapless = skirt_under(hem);
    strapless.line(&HALF, strapless.bust + 25.0);
    strapless.piece(40.0, strapless.bust);
    assert!(matches!(strapless.hangs_at(), Some(HoldAt::Bust(_))));
    assert_eq!(strapless.under(), [skirt], "under a top without straps");

    // Drawn whole, without the mirror.
    let round = [0.0, 60.0, 120.0, 180.0, -120.0, -60.0];
    let mut whole = Drawn::new(false);
    for height in [whole.waist, hem] {
        let mut nodes: Vec<_> = round.iter().map(|&a| whole.node(a, height)).collect();
        nodes.push(nodes[0]);
        whole.curve(nodes);
    }
    for angle in [40.0, -140.0] {
        whole.piece(angle, whole.hips);
        whole.piece(angle, whole.bust);
    }
    assert_eq!(whole.hangs_at(), None);
    let [skirt] = whole.under()[..] else {
        panic!("a skirt drawn whole: {:?}", whole.under())
    };
    assert!(matches!(skirt.hold, Some(HoldAt::Waist(_))), "{skirt:?}");
}

/// A skirt at the waist and the hem of a top at `hem`, with no top yet.
fn skirt_under(hem: f32) -> Drawn {
    let mut d = skirt(Drawn::new(true).waist);
    d.line(&HALF, hem);
    d
}

/// What is not two garments: a dress with a seam at the waist, a yoke, a top whose hem is too
/// near to the rim of the skirt, and two garments whose ease is held the same.
#[test]
fn one_garment_is_not_told_apart() {
    // A dress: the bodice is over the line the skirt is under.
    let mut dress = skirt(Drawn::new(true).waist);
    dress.piece(40.0, dress.bust);
    assert_eq!((dress.hangs_at(), dress.under()), (None, vec![]), "a dress");
    // The same with a second seam, and a piece between the two.
    let hem = f32::midpoint(dress.waist, dress.bust);
    dress.line(&HALF, hem);
    assert_eq!(dress.under().len(), 1, "a strip");
    dress.piece(140.0, f32::midpoint(dress.waist, hem));
    assert_eq!(
        (dress.hangs_at(), dress.under()),
        (None, vec![]),
        "a midriff"
    );

    // The hem of the top a few millimetres over the rim of the skirt.
    let waist = Drawn::new(true).waist;
    let mut near = skirt_under(waist + 0.5 * APART_MM);
    near.piece(40.0, near.bust);
    assert_eq!((near.hangs_at(), near.under()), (None, vec![]), "too near");

    // A low back: the hem of the top is lower at the back than the rim of the skirt at the front.
    let mut low = skirt(waist);
    let heights = [
        waist + 60.0,
        waist + 60.0,
        waist + 20.0,
        waist - 30.0,
        waist - 30.0,
    ];
    let nodes = HALF.iter().zip(heights).map(|(&a, h)| low.node(a, h));
    let nodes: Vec<_> = nodes.collect();
    low.curve(nodes);
    low.piece(40.0, low.bust);
    assert_eq!(low.under(), [], "lines that are not one over the other");

    // A skirt with a band over it, sewn to it, under a line left at the waist: the strip over
    // the band has no garment above it.
    let d = Drawn::new(true);
    let mut band = skirt(d.waist);
    let lower = f32::midpoint(d.waist, d.hips);
    band.line(&HALF, lower + 40.0);
    assert_eq!(band.under(), [], "a line across the skirt");
    band.piece(40.0, lower + 20.0);
    band.line(&HALF, lower);
    assert!(matches!(band.hangs_at(), Some(HoldAt::Waist(drop)) if drop > 0.0));
    assert_eq!(band.under(), [], "a band and a skirt sewn together");
}

/// Three garments, one over the other: a skirt on the hips, a band at the waist, a top.
#[test]
fn three_garments_apart() {
    let mut d = Drawn::new(true);
    let (waist, hips, bust) = (d.waist, d.hips, d.bust);
    let low = hips + 30.0;
    d.line(&HALF, low);
    d.piece(40.0, hips - 20.0);
    d.piece(140.0, hips - 20.0);
    let low_skirt = d.hangs_at();
    assert!(matches!(low_skirt, Some(HoldAt::Waist(drop)) if drop > 0.3));
    // The band: from the waist down to 30 mm over the skirt.
    d.line(&HALF, low + 30.0);
    d.line(&HALF, waist);
    d.piece(40.0, f32::midpoint(waist, low + 30.0));
    let band = d.hangs_at();
    assert!(
        matches!(band, Some(HoldAt::Waist(drop)) if drop < 0.1),
        "{band:?}"
    );
    let [under] = d.under()[..] else {
        panic!("a skirt under the band: {:?}", d.under())
    };
    assert_eq!(under.hold, low_skirt);
    // The top, without straps.
    let hem = f32::midpoint(waist, bust);
    d.line(&HALF, hem);
    d.line(&HALF, bust + 25.0);
    d.piece(40.0, bust);
    assert!(matches!(d.hangs_at(), Some(HoldAt::Bust(_))));
    let [first, second] = d.under()[..] else {
        panic!("two garments under the top: {:?}", d.under())
    };
    assert_eq!((first, second.hold), (under, band));
    assert!(
        first.above <= second.top && second.top < second.above,
        "{:?}",
        d.under()
    );
}

/// In the engine: the trousers hold, through a drag of the ease and in the print; the bodice does
/// not, nor do trousers without ease.
#[test]
fn the_engine_holds_the_trousers() {
    let load = |name: &str| {
        let mut engine = Engine::new();
        let json = golden(name, "project.json").map(|d| serde_json::to_string(&d).expect("json"));
        engine.submit(Command::LoadDocument {
            json: json.expect("a garment"),
        });
        engine.settle();
        engine
    };
    let ease = |engine: &mut Engine, mm: f32, gesture| {
        engine.submit(Command::Edit {
            edit: Edit::SetEase { mm },
            gesture,
        });
        engine.settle();
        engine.scene().body.waist_held()
    };
    let mut engine = load("pantaloni");
    assert!(engine.scene().body.waist_held());
    let gesture = GestureId(7);
    for mm in [9.0, 15.0, 20.0] {
        assert!(ease(&mut engine, mm, Some(gesture)), "{mm}");
    }
    engine.submit(Command::EndGesture { gesture });
    engine.settle();
    assert!(engine.scene().body.waist_held());
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.settle();
    assert!(engine.take_export().starts_with(b"%PDF-"));
    assert!(engine.scene().body.waist_held(), "printed");
    assert!(!ease(&mut engine, 0.0, None), "nothing to hold");

    let mut engine = load("corpetto-piega");
    assert!(!ease(&mut engine, 10.0, None));
}

/// Which girths the garments reach: the interface tells the ease of those alone.
#[test]
fn the_ease_is_told_at_the_girths_the_garment_reaches() {
    let told = |engine: &mut Engine| {
        let json = engine.write_update_json().expect("an update");
        let update: mou_core::UiUpdate = serde_json::from_str(json).expect("json");
        update.avatar.expect("the avatar").ease_reaches
    };
    let reaches = |name: &str| {
        let mut engine = Engine::new();
        let doc = golden(name, "project.json").expect("a garment");
        let json = serde_json::to_string(&doc).expect("json");
        let mut seen = Vec::new();
        for (size, ease) in [(38, 0.0), (44, 10.0), (54, 20.0)] {
            engine.submit(Command::LoadDocument { json: json.clone() });
            engine.submit(Command::Edit {
                edit: Edit::SetEase { mm: ease },
                gesture: None,
            });
            engine.submit(Command::ApplySize {
                size,
                gesture: GestureId(3),
            });
            engine.settle();
            seen.push(told(&mut engine));
        }
        assert!(seen.iter().all(|s| *s == seen[0]), "{name}: {seen:?}");
        seen[0]
    };
    // Bust, waist, hips.
    assert_eq!(reaches("pantaloni"), [false, true, true]);
    assert_eq!(reaches("gonna"), [false, true, true]);
    assert_eq!(reaches("corpetto-piega"), [true, true, false]);
    // The sleeve hangs as low as the hips, beside them.
    assert_eq!(reaches("corpetto-manica-lunga"), [true, true, false]);
    // Drawn to above the hips and let down past them.
    assert_eq!(reaches("abito"), [true; 3]);
    // Nothing on the body yet: none is left out.
    let mut engine = Engine::new();
    engine.settle();
    assert_eq!(told(&mut engine), [true; 3]);
}
