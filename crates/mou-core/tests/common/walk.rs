//! A garment worked on by chance: the commands the interface sends, one after the other, and after each
//! what must hold of any garment. A step names what it touches, not what it finds: a sequence that breaks
//! a rule is the same sequence when some of its steps are taken out, and that is how [`shortest`] makes
//! of a walk a test a person can read.
//!
//! A tap the interface would not offer is no step: [`Walk::step`] looks at the same chips and lists it does.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[path = "sewing_steps.rs"]
mod sewing_steps;

use glam::{DVec2, DVec3, Vec2, Vec3A};
use mou_core::scene::elastics::ElasticAt;
use mou_core::scene::entry::{Entry, NO_ROOM_MM, Verdict};
use mou_core::{
    BandEdgeView, CentreKind, Command, Copies, CurveId, CurveKind, Document, ELASTIC_WAIST_MM,
    EdgeEnd, EdgeKey, Edit, Engine, Event, FACING_DEFAULT_MM, FabricPreset, FlounceSpec, GestureId,
    Lost, Measurement, Mode, NodeId, Paper, PatternEdgeKind, PatternTarget, PatternView, PieceId,
    PieceRef, PieceStatus, PieceView, PointerDevice, PointerPhase, PointerRole, PrintWarning,
    RefLineKey, SizeState, TapLosses, UiUpdate, ViewPreset,
};
use mou_mesh::SurfacePoint;
use mou_mesh::body::{PassageWorkspace, SizeRow, TrunkGirths};

/// In place of a piece: the line is selected on the body.
pub const BODY: u32 = u32::MAX;
pub const FRONT: u32 = CurveId::CENTRE_FRONT.0;
pub const BACK: u32 = CurveId::CENTRE_BACK.0;
/// Two sides of a seam that differ by this cannot be sewn, mm.
const SEAM_MM: f64 = 1.0;
/// What a line drawn across the pieces may leave out of them all, mm²: a region too small to be one.
const LEFT_OUT_MM2: f64 = 2500.0;
/// The hem read here and the tape of the body may be off by this together, mm.
const TAPE_MM: f64 = 15.0;

/// What a person does, once. Pieces, lines and nodes by their id; mm, or px of the body seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// The switch of a thing sewn to a line, with its edge selected on a piece, or on the [`BODY`].
    Tap(&'static str, u32, u32),
    /// The chips of the centre of a piece: fold, seam, open.
    Centre(&'static str, u32, u32),
    /// Buttons of so many mm down a centre: the other chips take them away.
    Buttons(u8, u32, u32),
    /// The slider of a band, a cuff or a flounce; `true` leaves its gesture open.
    Height(&'static str, u32, f64, bool),
    /// A drag on the table from the middle of an edge: so much outwards and along it.
    Drag(&'static str, u32, u32, f32, f32, bool),
    Margin(u32, u32, f64),
    Drop(u32, f64),
    Gather(u32, u32),
    /// The opening of an edge back to nothing.
    Unspread(u32, u32),
    Size(u32),
    Ease(f32),
    Form(f32),
    Fabric(usize),
    Measure(usize, f64, bool),
    Mirror,
    Trace(usize),
    /// A line drawn on the body seen from the front (or the back), from a point to another.
    Stroke(bool, [f32; 2], [f32; 2]),
    /// A node dragged, its line selected first.
    Node(u32, f32, f32, bool),
    /// A line dragged by its middle, selected first.
    Bend(u32, f32, f32),
    Soft(u32),
    DeleteLine(u32),
    DeleteNode(u32),
    DeletePiece(u32),
    /// A tap of the piece tool.
    Zone(bool, [f32; 2]),
    Pair(u32),
    SewCentres(u32),
    /// As a program that does not look at the chips would send it.
    Flounce(u32),
    Undo,
    Redo,
    Reopen,
}

/// A rule broken: which, and by what.
#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    pub rule: &'static str,
    pub what: String,
}

fn fault<T>(rule: &'static str, what: impl Into<String>) -> Result<T, Fault> {
    let what = what.into();
    Err(Fault { rule, what })
}

pub struct Walk {
    pub engine: Engine,
    /// The document as opened, and how many steps of the history were made before.
    start: (Box<Document>, usize),
    gesture: u32,
    /// The last command of each drag that was left open: its `up`, one for each pointer still down.
    up: Vec<Command>,
    /// The cloth of the pieces taken away, that is of none since.
    gone: Cloth,
    /// The last size worn.
    size: u32,
}

/// Places of the body, each with the area round it, mm².
type Cloth = Vec<(SurfacePoint, f64)>;

pub fn golden(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    std::fs::read_to_string(path).expect("a golden garment")
}

type Held = BTreeSet<(&'static str, u32)>;

/// What the pattern has: kind and line; with `off`, what is asked and is not on it.
pub fn sewn(v: &PatternView, off: bool) -> Held {
    let mut out = BTreeSet::new();
    macro_rules! of {
        ($($kind:literal $list:ident),*) => {$(
            let own = v.$list.iter().filter(|c| c.problem.is_some() == off);
            out.extend(own.map(|c| ($kind, c.curve.0)));
        )*};
    }
    of!("zip" closures, "slit" slits, "pocket" pockets, "band" bands, "facing" facings,
        "flounce" flounces, "collar" collars, "cuff" cuffs, "elastic" elastics);
    let zip = |k: u32| v.closures[k as usize].curve.0;
    let flies = v.flies.iter().filter(|c| c.problem.is_some() == off);
    out.extend(flies.map(|c| ("fly", zip(c.closure))));
    for c in v.laps.iter().filter(|c| c.problem.is_some() == off) {
        let piece = v.pieces.iter().find(|p| p.id == c.piece).expect("a piece");
        out.insert(("buttons", piece.edges[c.edge as usize].curve.0));
    }
    out
}

/// The centres left open without buttons.
fn left_open(v: &PatternView) -> BTreeSet<u32> {
    let edges = v.pieces.iter().flat_map(|p| &p.edges);
    let open = edges.filter(|e| e.kind == PatternEdgeKind::CentreOpen);
    let open: BTreeSet<u32> = open.map(|e| e.curve.0).collect();
    let buttons = sewn(v, false);
    let bare = |c: &u32| !buttons.contains(&("buttons", *c));
    open.into_iter().filter(bare).collect()
}

/// The centres that open, with buttons or without.
fn centres_undone(v: &PatternView) -> BTreeSet<u32> {
    let buttons = sewn(v, false).into_iter().filter(|own| own.0 == "buttons");
    let mut out = left_open(v);
    out.extend(buttons.map(|own| own.1));
    out
}

/// What the document has of each piece, but for where its seed is.
fn settings(engine: &Engine) -> BTreeMap<u32, String> {
    let doc = engine.document();
    let edges = &doc.edges;
    let of = |p: PieceRef<'_>| {
        let own = |edge: &EdgeKey| edge.piece == p.id;
        let allowances: Vec<_> = edges.allowances().filter(|(e, _)| own(e)).collect();
        let centres: Vec<_> = edges.centres().filter(|(e, _)| own(e)).collect();
        let spreads: Vec<_> = edges.spreads().filter(|(e, _)| own(e)).collect();
        let gathered = edges.gathered_edges().iter().filter(|e| own(e));
        let gathered: Vec<_> = gathered.collect();
        let copies = doc.mirrored.copies(p.id);
        let all = (p.name, copies, allowances, centres, spreads, gathered);
        (p.id.0, format!("{all:?}"))
    };
    doc.pieces.iter().map(of).collect()
}

/// What is gone of `before`, as the program says it.
fn lost(before: &Held, after: &Held) -> Lost {
    let mut out = Lost::default();
    for &(kind, curve) in before.difference(after) {
        match kind {
            "zip" => out.zip |= !before.contains(&("fly", curve)),
            "fly" => out.fly = true,
            "slit" => out.slit = true,
            "pocket" => out.pocket = true,
            "band" => out.band = true,
            "facing" => out.facing = true,
            "flounce" => out.flounce = true,
            "collar" => out.collar = true,
            "cuff" => out.cuff = true,
            "buttons" => out.buttons = true,
            "elastic" => out.elastic = true,
            _ => panic!("no word for {kind}"),
        }
    }
    out
}

/// The line of what the border along `curve` has, of a list that says the edges it is sewn to.
fn beside(v: &PatternView, edges: &[BandEdgeView], curve: CurveId) -> Option<usize> {
    let line = |e: &BandEdgeView| {
        let piece = v.pieces.iter().find(|p| p.id == e.piece);
        Some(piece?.edges.get(e.edge as usize)?.curve)
    };
    let on = edges.iter().find(|e| line(e) == Some(curve));
    on.map(|e| e.band as usize)
}

impl Walk {
    /// `None`: an empty project.
    pub fn new(name: Option<&str>) -> Self {
        Self::open(name.map(golden))
    }

    fn open(json: Option<String>) -> Self {
        let mut engine = Engine::new();
        engine.set_viewport(900.0, 1000.0, 1.0);
        if let Some(json) = json {
            engine.submit(Command::LoadDocument { json });
        }
        let start = (Box::new(engine.document().clone()), 0);
        let mut walk = Self {
            engine,
            start,
            gesture: 100,
            up: Vec::new(),
            gone: Vec::new(),
            size: 42,
        };
        walk.mode(Mode::Pattern);
        walk.start = (
            Box::new(walk.engine.document().clone()),
            walk.engine.history().undo_steps(),
        );
        walk
    }

    pub fn view(&self) -> &PatternView {
        self.engine.scene().pattern.view()
    }

    fn settle(&mut self) {
        let updates = self.engine.settle();
        assert!(updates < mou_core::SETTLE_MAX_UPDATES, "it never settles");
    }

    fn mode(&mut self, mode: Mode) {
        self.engine.submit(Command::SetMode { mode });
        self.settle();
    }

    fn gesture(&mut self) -> GestureId {
        self.gesture += 1;
        GestureId(self.gesture)
    }

    fn send(&mut self, cmd: Command) {
        self.engine.submit(cmd);
        self.settle();
    }

    fn edit(&mut self, edit: Edit) {
        let gesture = Some(self.gesture());
        self.send(Command::Edit { edit, gesture });
    }

    /// Selects the edge, as a tap on it does.
    fn select(&mut self, piece: u32, curve: CurveId) {
        if piece == BODY {
            self.mode(Mode::Lines);
            self.send(Command::SelectCurve { id: curve });
            return;
        }
        let (gesture, piece) = (self.gesture(), PieceId(piece));
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            self.engine.submit(Command::PatternPointer {
                phase,
                gesture,
                at_mm: [0.0, 0.0],
                target: PatternTarget::Edge { piece, curve },
            });
        }
        self.settle();
    }

    fn on_table(&self, piece: u32, curve: CurveId) -> bool {
        let mut pieces = self.view().pieces.iter();
        pieces
            .any(|p| (piece == BODY || p.id.0 == piece) && p.edges.iter().any(|e| e.curve == curve))
    }

    fn sewable(&self, curve: CurveId) -> bool {
        use PatternEdgeKind::{CentreSeam, Free, Seam};
        let mut edges = self.view().pieces.iter().flat_map(|p| &p.edges);
        edges.any(|e| e.curve == curve && matches!(e.kind, Seam | CentreSeam | Free))
    }

    /// The commands of the switch `kind` on the line selected, whether they put it, and what the
    /// interface says they take away; `None` where it is not offered.
    #[allow(clippy::too_many_lines)] // One arm for each switch.
    fn offered(&self, kind: &str, curve: CurveId, gesture: GestureId) -> Option<Offer> {
        let v = self.view();
        let chips = self.engine.interaction();
        let said = chips.losses.unwrap_or_default();
        let edit = |edit| Command::Edit {
            edit,
            gesture: Some(gesture),
        };
        let own = |list: &[CurveId], edges: &[BandEdgeView]| {
            let at = list.iter().position(|c| *c == curve);
            at.or_else(|| beside(v, edges, curve)).map(|k| list[k])
        };
        let lines = |it: &mut dyn Iterator<Item = CurveId>| it.collect::<Vec<_>>();
        let band = own(&lines(&mut v.bands.iter().map(|b| b.curve)), &v.band_edges);
        let facing = own(
            &lines(&mut v.facings.iter().map(|b| b.curve)),
            &v.facing_edges,
        );
        let collar = own(
            &lines(&mut v.collars.iter().map(|b| b.curve)),
            &v.collar_edges,
        );
        let cuff = own(&lines(&mut v.cuffs.iter().map(|b| b.curve)), &v.cuff_edges);
        let elastics = lines(&mut v.elastics.iter().map(|b| b.curve));
        // One that does not hold has no edges: the chip says whose the border is.
        let refused = chips.elastic.map(|c| c.curve);
        let refused = refused.filter(|c| elastics.contains(c));
        let elastic = own(&elastics, &v.elastic_edges).or(refused);
        // What takes the place of an elastic takes it off, in one step.
        let no_elastic = |curve| Command::SetElastic {
            curve,
            mm: None,
            gesture,
        };
        let holds = |c: &CurveId| sewn(v, false).contains(&("elastic", c.0));
        let elastic_there = elastic.filter(holds);
        let instead = elastic_there.map(no_elastic);
        let no_band = |c| edit(Edit::SetBand { curve: c, mm: None });
        let no_facing = |c| edit(Edit::SetFacing { curve: c, mm: None });
        let no_collar = |curve| Command::SetCollar {
            curve,
            on: false,
            gesture,
        };
        let (on, said, cmds) = match kind {
            "zip" | "slit" => {
                let zip = kind == "zip";
                let chip = if zip { chips.closure } else { chips.slit }?;
                if !chip.on && chip.problem.is_some() {
                    return None;
                }
                let (curve, on) = (chip.curve, !chip.on);
                let cmd = if zip {
                    Command::SetZip { curve, on, gesture }
                } else {
                    Command::SetSlit { curve, on, gesture }
                };
                (on, if zip { said.zip } else { said.slit }, vec![cmd])
            }
            "fly" => {
                let chip = chips.closure.filter(|c| c.on && c.problem.is_none())?;
                let (curve, on) = (chip.curve, !chip.fly?);
                (on, None, vec![Command::SetFly { curve, on, gesture }])
            }
            "pocket" => {
                let chip = chips.pocket.filter(|c| c.on || c.problem.is_none())?;
                let (curve, on) = (chip.curve, !chip.on);
                (
                    on,
                    said.pocket,
                    vec![Command::SetPocket { curve, on, gesture }],
                )
            }
            "flounce" => {
                if let Some(own) = v.flounces.first()
                    && (own.curve == curve || beside(v, &v.flounce_edges, curve).is_some())
                {
                    let (curve, flounce) = (own.curve, None);
                    let cmd = Command::SetFlounce {
                        curve,
                        flounce,
                        gesture,
                    };
                    (false, None, vec![cmd])
                } else {
                    chips
                        .flounce
                        .filter(|c| c.curve == curve && c.problem.is_none())?;
                    let off = v.flounces.first().map(|own| (own.curve, None));
                    let put = (curve, Some(FlounceSpec::FIRST));
                    let cmds = off.into_iter().chain([put]);
                    let cmds = cmds.map(|(curve, flounce)| Command::SetFlounce {
                        curve,
                        flounce,
                        gesture,
                    });
                    (true, None, cmds.collect())
                }
            }
            "band" => {
                if let Some(own) = band {
                    (false, None, vec![no_band(own)])
                } else if v.waist.contains(&curve) {
                    let mm = Some(40.0);
                    let put = edit(Edit::SetBand { curve, mm });
                    let off = instead.into_iter().chain(facing.map(no_facing));
                    (true, said.band, off.chain([put]).collect())
                } else {
                    return None;
                }
            }
            "facing" if collar.is_none() && !v.collarable.contains(&curve) => {
                if let Some(own) = facing {
                    (false, None, vec![no_facing(own)])
                } else if v.faceable.contains(&curve) {
                    let mm = Some(FACING_DEFAULT_MM);
                    let put = edit(Edit::SetFacing { curve, mm });
                    let off = instead.into_iter().chain(band.map(no_band));
                    (true, said.facing, off.chain([put]).collect())
                } else {
                    return None;
                }
            }
            // One finish for a neckline.
            "bias" | "facing" | "collar" => {
                if collar.is_none() && !v.collarable.contains(&curve) {
                    return None;
                }
                let holds = |c: CurveId| sewn(v, false).contains(&("collar", c.0));
                let now = if collar.is_some_and(holds) {
                    "collar"
                } else if facing.is_some() {
                    "facing"
                } else {
                    "bias"
                };
                let chip = chips.collar.filter(|c| c.problem.is_none());
                if kind == now
                    || (kind == "collar" && chip.is_none())
                    || (kind == "facing" && facing.is_none() && !v.faceable.contains(&curve))
                {
                    return None;
                }
                if kind == "bias" {
                    return Some(Offer {
                        on: false,
                        said: said.bias.unwrap_or_default(),
                        cmds: vec![Command::SetBias { curve, gesture }],
                        instead: false,
                    });
                }
                let mut cmds: Vec<_> = band.map(no_band).into_iter().collect();
                cmds.extend(facing.filter(|_| kind != "facing").map(no_facing));
                cmds.extend(collar.filter(|_| kind != "collar").map(no_collar));
                match kind {
                    "facing" if facing.is_none() => {
                        let mm = Some(FACING_DEFAULT_MM);
                        cmds.push(edit(Edit::SetFacing { curve, mm }));
                    }
                    "collar" => {
                        let curve = collar.unwrap_or(curve);
                        cmds.push(Command::SetCollar {
                            curve,
                            on: true,
                            gesture,
                        });
                    }
                    _ => {}
                }
                let said = match kind {
                    "facing" => said.facing,
                    _ => said.collar,
                };
                (true, said, cmds)
            }
            "frontZip" => {
                let chip = chips
                    .collar
                    .filter(|c| c.zip_mm.is_some() && c.problem.is_some())?;
                let curve = chip.curve;
                let cmd = Command::SetFrontZip { curve, gesture };
                (true, said.front_zip, vec![cmd])
            }
            "cuff" => {
                if let Some(curve) = cuff {
                    let mm = None;
                    let cmd = Command::SetCuff { curve, mm, gesture };
                    (false, said.cuff, vec![cmd])
                } else {
                    chips
                        .cuff
                        .filter(|c| c.most_mm.is_some() && c.problem.is_none())?;
                    if !v.cuffable.contains(&curve) {
                        return None;
                    }
                    let mm = Some(60.0);
                    let put = Command::SetCuff { curve, mm, gesture };
                    (true, said.cuff, instead.into_iter().chain([put]).collect())
                }
            }
            "elastic" => {
                if let Some(curve) = elastic {
                    (false, said.elastic, vec![no_elastic(curve)])
                } else {
                    let chip = chips.elastic.filter(|c| c.problem.is_none())?;
                    let mm = match chip.at {
                        ElasticAt::Waist => ELASTIC_WAIST_MM,
                        _ => chip.min_mm,
                    };
                    let (curve, mm) = (chip.curve, Some(mm));
                    let put = Command::SetElastic { curve, mm, gesture };
                    (true, said.elastic, vec![put])
                }
            }
            _ => panic!("no switch {kind}"),
        };
        Some(Offer {
            on,
            said: said.unwrap_or_default(),
            cmds,
            instead: on && elastic_there.is_some() && ["band", "facing", "cuff"].contains(&kind),
        })
    }

    /// One switch, with what the interface says of it before and what the pattern is after.
    fn tap(&mut self, kind: &'static str, piece: u32, curve: CurveId) -> Result<(), Fault> {
        if !self.on_table(piece, curve) {
            return Ok(());
        }
        self.select(piece, curve);
        let gesture = self.gesture();
        let Some(offer) = self.offered(kind, curve, gesture) else {
            self.mode(Mode::Pattern);
            return Ok(());
        };
        self.mode(Mode::Pattern);
        let before = sewn(self.view(), false);
        let (was, worn) = (self.engine.document().clone(), self.way_in());
        let was_open = left_open(self.view());
        let wrong = self.wrong_lines();
        if piece == BODY {
            self.mode(Mode::Lines);
        }
        for cmd in offer.cmds {
            self.engine.submit(cmd);
        }
        // The switches of a seam send one command and no end of their gesture.
        if !["zip", "fly", "slit", "pocket"].contains(&kind) {
            self.engine.submit(Command::EndGesture { gesture });
        }
        self.settle();
        // Taken back whole, and the chip says why.
        if ["elastic", "zip"].contains(&kind) && offer.on && *self.engine.document() == was {
            self.select(piece, curve);
            let chips = self.engine.interaction();
            let why = match kind {
                "elastic" => chips.elastic.is_some_and(|c| c.problem.is_some()),
                _ => chips.closure.is_some_and(|c| c.problem.is_some()),
            };
            self.mode(Mode::Pattern);
            if why {
                return Ok(());
            }
            return fault(
                "refused",
                format!("{kind} is offered, and nothing says why it is not there"),
            );
        }
        self.mode(Mode::Pattern);
        let after = sewn(self.view(), false);
        let mut is = lost(&before, &after);
        let mut said = offer.said;
        if kind == "elastic" {
            // It sews the centres that reach its border.
            let opened = left_open(self.view());
            is.open = !is.buttons && was_open.difference(&opened).next().is_some();
        }
        if !offer.on {
            // What is switched off goes by itself; the bias says what it takes the place of.
            match kind {
                "zip" => (is.zip, is.fly) = (false, false),
                "fly" => is.fly = false,
                "slit" => is.slit = false,
                "pocket" => is.pocket = false,
                "band" => is.band = false,
                "flounce" => is.flounce = false,
                "cuff" => is.cuff = false,
                "elastic" => is.elastic = false,
                "bias" => {}
                _ => (is.collar, is.facing) = (false, false),
            }
        } else if kind == "facing" {
            // Said by the sentence of the switch.
            (said.band, is.band) = (false, false);
        }
        // The end of a sleeve drawn with a sharp bend may touch itself farther up: said on the line.
        if self.wrong_lines() > wrong {
            return Ok(());
        }
        if is != said {
            return fault(
                "unsaid",
                format!(
                    "{kind} on={}: said {}, gone {}",
                    offer.on,
                    words(said),
                    words(is)
                ),
            );
        }
        // Without the elastic it took the place of the wearer needs a zip, and the table offers it.
        let entry = self.view().entry.as_ref();
        if !(offer.instead && entry.is_some_and(|e| e.remedy.is_some())) {
            self.shut(worn.as_ref(), offer.on)?;
        }
        // Of the others the pattern says after the tap why they do not hold.
        let named = [
            "zip", "slit", "pocket", "flounce", "collar", "cuff", "elastic",
        ];
        if offer.on && named.contains(&kind) {
            let own = sewn(self.view(), true);
            if own.contains(&(kind, curve.0)) && !before.contains(&(kind, curve.0)) {
                return fault("refused", format!("{kind} is offered and does not hold"));
            }
        }
        Ok(())
    }

    fn centre(&mut self, kind: &str, piece: u32, curve: CurveId) -> Result<(), Fault> {
        if !self.on_table(piece, curve) || !curve.is_centre() || piece == BODY {
            return Ok(());
        }
        self.select(piece, curve);
        let all: TapLosses = self.engine.interaction().losses.unwrap_or_default();
        let (kind, said) = match kind {
            "fold" => (CentreKind::Fold, all.fold),
            "seam" => (CentreKind::Seam, all.seam),
            _ => (CentreKind::Open, all.open),
        };
        let worn = self.way_in();
        let mut before = sewn(self.view(), false);
        let edge = EdgeKey {
            piece: PieceId(piece),
            curve,
        };
        self.edit(Edit::SetEdgeCentre {
            edge,
            kind: Some(kind),
        });
        self.shut(worn.as_ref(), false)?;
        // The chip of the buttons goes off by the tap itself.
        before.remove(&("buttons", curve.0));
        self.compare(&format!("{kind:?}"), &before, said)
    }

    fn buttons(&mut self, mm: u8, piece: u32, curve: CurveId) -> Result<(), Fault> {
        if !self.on_table(piece, curve) || !curve.is_centre() || piece == BODY {
            return Ok(());
        }
        self.select(piece, curve);
        if self.engine.interaction().buttons_shut.is_some() {
            return Ok(());
        }
        let said = self.engine.interaction().losses.unwrap_or_default().buttons;
        let worn = self.way_in();
        let mut before = sewn(self.view(), false);
        // Others in the place of those there: no loss.
        before.remove(&("buttons", curve.0));
        let gesture = self.gesture();
        let mm = Some(mm);
        let was = self.engine.document().clone();
        self.send(Command::SetButtons { curve, mm, gesture });
        // Taken back whole, once the garment with them is known to let nobody in, and the chip says why.
        if *self.engine.document() == was {
            self.select(piece, curve);
            if self.engine.interaction().buttons_shut.is_some() {
                return Ok(());
            }
        }
        self.shut(worn.as_ref(), false)?;
        // The zip they make needless goes with them, and the line beside the garment says it.
        let zip = self.engine.interaction().buttons.and_then(|note| note.zip);
        if zip.is_some() {
            before.retain(|own| own.0 != "zip" || sewn(self.view(), false).contains(own));
        }
        self.compare("buttons", &before, said)
    }

    fn compare(&self, tap: &str, before: &Held, said: Option<Lost>) -> Result<(), Fault> {
        let is = lost(before, &sewn(self.view(), false));
        let said = said.unwrap_or_default();
        if is == said {
            return Ok(());
        }
        fault(
            "unsaid",
            format!("{tap}: said {}, gone {}", words(said), words(is)),
        )
    }

    /// The middle of an edge on the table, and the ways outwards and along it.
    fn grip(&self, piece: u32, curve: CurveId) -> Option<(DVec2, DVec2, DVec2)> {
        let piece = self.view().pieces.iter().find(|p| p.id.0 == piece)?;
        let edge = piece.edges.iter().find(|e| e.curve == curve)?;
        let geometry = self.engine.pattern_geometry();
        let point = |i: u32| {
            let i = 2 * i as usize;
            let [x, y] = piece.at_mm;
            DVec2::new(f64::from(x + geometry[i]), f64::from(y + geometry[i + 1]))
        };
        let mid = edge.span.offset + edge.span.count.checked_sub(2)? / 2;
        let (a, b) = (point(mid), point(mid + 1));
        let d = (b - a).try_normalize()?;
        Some(((a + b) / 2.0, DVec2::new(-d.y, d.x), d))
    }

    fn drag(&mut self, what: &str, piece: u32, curve: CurveId, by: [f32; 2], open: bool) {
        let Some((at, out, along)) = self.grip(piece, curve) else {
            return;
        };
        let (gesture, piece) = (self.gesture(), PieceId(piece));
        let edge = EdgeKey { piece, curve };
        let edges = self.view().pieces.iter().filter(|p| p.id == piece);
        let own = |f: &dyn Fn(&mou_core::PatternEdgeView) -> bool| {
            let mut edges = edges.clone().flat_map(|p| &p.edges);
            edges.any(|e| e.curve == curve && f(e))
        };
        let there = match what {
            "hem" => own(&|e| e.hem),
            "spread" => own(&|e| e.opens || e.asked.is_some()),
            "zip" => self
                .view()
                .closures
                .iter()
                .any(|c| c.curve == curve && c.problem.is_none()),
            "slit" => self
                .view()
                .slits
                .iter()
                .any(|c| c.curve == curve && c.problem.is_none()),
            _ => own(&|e| matches!(e.kind, PatternEdgeKind::Seam | PatternEdgeKind::Free)),
        };
        if !there {
            return;
        }
        let target = match what {
            "hem" => PatternTarget::Edge { piece, curve },
            "spread" => PatternTarget::Spread {
                edge,
                end: EdgeEnd::Last,
            },
            "zip" => PatternTarget::Closure { piece, curve },
            "slit" => PatternTarget::Slit { piece, curve },
            _ => PatternTarget::Margin { piece, curve },
        };
        let from = if what == "margin" { at + 5.0 * out } else { at };
        let by = f64::from(by[0]) * out + f64::from(by[1]) * along;
        for k in 0..=5_u8 {
            #[allow(clippy::cast_possible_truncation)]
            let at_mm = (from + f64::from(k.min(4)) / 4.0 * by).as_vec2().to_array();
            let phase = match k {
                0 => PointerPhase::Down,
                5 => PointerPhase::Up,
                _ => PointerPhase::Move,
            };
            let cmd = Command::PatternPointer {
                phase,
                gesture,
                at_mm,
                target,
            };
            if k == 5 && open {
                self.up.push(cmd);
                break;
            }
            self.engine.submit(cmd);
            self.engine.process();
        }
        self.settle();
    }

    fn px(&self, p: Vec3A) -> Option<Vec2> {
        let camera = self.engine.camera();
        let viewport = self.engine.viewport();
        let view = camera.proj(viewport.aspect()) * camera.view();
        Some(mou_math::project_to_px(view, p.into(), viewport.size_css())?.0)
    }

    fn look(&mut self, front: bool) {
        let view = if front {
            ViewPreset::Front
        } else {
            ViewPreset::Back
        };
        self.send(Command::CameraView { view });
    }

    fn stroke(&mut self, from: Vec2, to: Vec2, open: bool) {
        let gesture = self.gesture();
        for k in 0..=7_u8 {
            let phase = match k {
                0 => PointerPhase::Down,
                7 => PointerPhase::Up,
                _ => PointerPhase::Move,
            };
            let at = from.lerp(to, f32::from(k.min(6)) / 6.0);
            let cmd = Command::Pointer {
                phase,
                x_px: at.x,
                y_px: at.y,
                role: PointerRole::Tool,
                device: PointerDevice::Mouse,
                gesture,
            };
            if k == 7 && open {
                self.up.push(cmd);
                break;
            }
            self.engine.submit(cmd);
            self.engine.process();
        }
        self.settle();
    }

    /// Takes hold of a line at its node, or in the middle, and drags it.
    fn pull(&mut self, curve: CurveId, node: Option<NodeId>, by: Vec2, open: bool) {
        self.mode(Mode::Lines);
        self.send(Command::SelectCurve { id: curve });
        let scene = self.engine.scene();
        let at = if let Some(node) = node {
            let anchor = self.engine.document().lines.node(node);
            let point = anchor.and_then(|at| scene.body.surface_point(at));
            point.map(|p| p.position(scene.body.topology(), scene.body.positions()))
        } else {
            let mut all = scene.curves.curves().iter();
            let own = all.find(|c| c.id() == curve);
            own.and_then(|c| {
                c.polyline()
                    .points
                    .get(c.polyline().points.len() / 3)
                    .copied()
            })
        };
        let Some(at) = at else { return };
        self.look(at.z >= 0.0);
        if let Some(from) = self.px(at) {
            self.stroke(from, from + by, open);
        }
    }

    /// Whether the last line drawn begins and ends on one line: what it cuts out of it is an opening,
    /// a dart or a lower neckline, and no piece.
    ///
    /// So does one that goes from a dart to the line the dart is of, and one that goes on beyond the line
    /// it comes back to.
    fn opens(&self) -> bool {
        let lines = &self.engine.document().lines;
        let Some(own) = lines.curves().max_by_key(|c| c.id) else {
            return false;
        };
        let notch = || {
            let sides = self.view().pieces.iter().flat_map(|p| {
                let on = |k: usize| p.edges[k % p.edges.len()].curve;
                let n = p.edges.len();
                let own = move |k: &usize| on(*k) == own.id;
                (0..n).filter(own).map(move |k| [on(k + n - 1), on(k + 1)])
            });
            let mut sides = sides.peekable();
            sides.peek().is_some() && sides.all(|[a, b]| a == b)
        };
        if notch() {
            return true;
        }
        if own.is_closed() {
            return false;
        }
        let ends = [own.nodes.first(), own.nodes.last()].map(Option::<&NodeId>::copied);
        let on = |end: Option<NodeId>| -> BTreeSet<CurveId> {
            let others = lines.curves().filter(|c| c.id != own.id);
            let on = others.filter(|c| end.is_some_and(|end| c.nodes.contains(&end)));
            on.map(|c| c.id).collect()
        };
        let [a, b] = ends.map(on);
        let mut darts = self.view().pieces.iter().flat_map(|p| &p.edges);
        let dart = darts.any(|e| {
            let on = a.contains(&e.curve) || b.contains(&e.curve);
            on && e.kind == PatternEdgeKind::Dart
        });
        // Down to the centre, also where another line ends there.
        let body = &self.engine.scene().body;
        let centre = ends.into_iter().flatten().any(|end| {
            let at = lines.node(end).and_then(|at| body.surface_point(at));
            at.is_some_and(|p| p.position(body.topology(), body.positions()).x.abs() < 0.5)
        });
        dart || centre || !a.is_disjoint(&b) || a.is_empty() || b.is_empty()
    }

    /// The pieces that have an area of their own, larger than a gap between two lines, and the area.
    fn with_area(&self) -> BTreeMap<u32, f64> {
        let pieces = self.engine.pieces_view().pieces.iter();
        let own = pieces.filter(|p| p.status == PieceStatus::Ok && p.area_mm2 > LEFT_OUT_MM2);
        own.map(|p| (p.id.0, p.area_mm2)).collect()
    }

    /// Another body takes no piece away and changes no setting of one.
    fn keeps(&self, had: &BTreeMap<u32, String>) -> Result<(), Fault> {
        let now = settings(&self.engine);
        let other = had.iter().find(|&(id, own)| now.get(id) != Some(own));
        other.map_or(Ok(()), |(id, own)| {
            fault("kept", format!("piece {id}: {own}, then {:?}", now.get(id)))
        })
    }

    /// To `size` and back, in a copy: the pieces, their settings and their cloth are as they were.
    fn round_trip(&mut self, size: u32) -> Result<(), Fault> {
        let mut other = Self::open(Some(self.save()));
        let from = std::mem::replace(&mut self.size, size);
        let wear = |other: &mut Self, size: u32| {
            let gesture = other.gesture();
            other.send(Command::ApplySize { size, gesture });
        };
        // The measures may have changed since.
        wear(&mut other, from);
        let had = (settings(&other.engine), other.worn_pieces());
        wear(&mut other, size);
        wear(&mut other, from);
        other.keeps(&had.0)?;
        let now = other.worn_pieces();
        if now != had.1 {
            return fault(
                "round trip",
                format!("{from}, {size}, {from}: {:?}, then {now:?}", had.1),
            );
        }
        Ok(())
    }

    /// The pieces that have an area, and it, cm².
    fn worn_pieces(&self) -> Vec<(u32, String)> {
        let views = self.engine.pieces_view().pieces.iter();
        let worn = views.filter(|p| p.status == PieceStatus::Ok);
        worn.map(|p| (p.id.0, format!("{:.0}", p.area_mm2 / 100.0)))
            .collect()
    }

    /// The cloth of each piece that has an area.
    fn cloth(&self) -> BTreeMap<u32, Cloth> {
        let (body, pieces) = (&self.engine.scene().body, &self.engine.scene().pieces);
        let mut out = BTreeMap::new();
        let Some(mesh) = pieces.mesh() else {
            return out;
        };
        let mut at: Vec<Vec3A> = Vec::new();
        mesh.positions(body.topology(), body.positions(), &mut at);
        for region in 0..mesh.region_count {
            let Some(piece) = pieces.region_owner(region) else {
                continue;
            };
            let faces = mesh.region_faces(region).iter().filter_map(|face| {
                let parent = *mesh.parent.get(face.index())?;
                let corners = mesh.topo.triangles()[face.index()];
                let mut uv = [0.0; 2];
                for v in corners {
                    let corner = mesh.origin[v as usize].on_face(body.topology(), parent)?;
                    uv[0] += corner.uv[0] / 3.0;
                    uv[1] += corner.uv[1] / 3.0;
                }
                let [a, b, c] = corners.map(|v| at[v as usize]);
                let mm2 = f64::from((b - a).cross(c - a).length() / 2.0);
                Some((SurfacePoint::new(parent, uv)?, mm2))
            });
            out.insert(piece.0, faces.collect());
        }
        out
    }

    /// The cloth of a piece taken away comes back by an undo, a new line or a tap there, not as another
    /// piece that leaves its own; a piece that a line no longer ends may well grow over it.
    fn no_cloth_back(&mut self, step: &Step, before: &BTreeMap<u32, Cloth>) -> Result<(), Fault> {
        if self.gone.is_empty() {
            return Ok(());
        }
        let pieces = &self.engine.scene().pieces;
        let Some(mesh) = pieces.mesh() else {
            return Ok(());
        };
        let asked = matches!(
            step,
            Step::Undo | Step::Redo | Step::Zone(..) | Step::Trace(_) | Step::Stroke(..)
        );
        for p in &self.engine.pieces_view().pieces {
            let Some(region) = pieces.region(p.id).filter(|_| p.status == PieceStatus::Ok) else {
                continue;
            };
            let within = |cloth: &Cloth| -> f64 {
                let here = cloth.iter().filter(|c| mesh.region_at(c.0) == Some(region));
                here.map(|c| c.1).sum()
            };
            let back = within(&self.gone);
            let own = before.get(&p.id.0);
            let all: f64 = own.into_iter().flatten().map(|c| c.1).sum();
            // A small piece may lose most of its cloth to another size: the area is still the one it had if
            // more of it was its own than of the piece taken away.
            let kept = own.map_or(0.0, within);
            let left = kept <= 0.5 * all && kept < back;
            if !asked && back > 0.5 * p.area_mm2 && left {
                return fault(
                    "back",
                    format!(
                        "piece {} has {:.0} cm² of a piece taken away",
                        p.id.0,
                        back / 100.0
                    ),
                );
            }
        }
        let free = |p: SurfacePoint| {
            let region = mesh.region_at(p);
            region.is_none_or(|r| pieces.region_owner(r).is_none())
        };
        self.gone.retain(|c| free(c.0));
        Ok(())
    }

    fn whole_pieces(&self) -> bool {
        let mut pieces = self.engine.pieces_view().pieces.iter();
        pieces.all(|p| p.status == PieceStatus::Ok)
    }

    /// The lines that do not cut the body: each is marked, with why.
    fn wrong_lines(&self) -> usize {
        let lines = self.engine.lines_view().curves.iter();
        lines.filter(|c| c.problem.is_some()).count()
    }

    fn worn_area(&self) -> f64 {
        let pieces = self.engine.pieces_view().pieces.iter();
        pieces
            .filter(|p| p.status == PieceStatus::Ok)
            .map(|p| p.area_mm2)
            .sum()
    }

    fn undo_all(&mut self) -> Result<(), Fault> {
        let end = self.engine.document().clone();
        let steps = self.engine.history().undo_steps();
        let Some(steps) = steps.checked_sub(self.start.1) else {
            return Ok(());
        };
        for _ in 0..steps {
            self.engine.submit(Command::Undo {});
        }
        self.settle();
        if *self.engine.document() != *self.start.0
            || json(self.engine.document()) != json(&self.start.0)
        {
            return fault("undo", "not the document it was opened with");
        }
        for _ in 0..steps {
            self.engine.submit(Command::Redo {});
        }
        self.settle();
        if *self.engine.document() != end || json(self.engine.document()) != json(&end) {
            return fault("redo", "not the document it was undone from");
        }
        Ok(())
    }

    fn save(&mut self) -> String {
        self.send(Command::SaveDocument {});
        self.engine.take_document()
    }

    /// Another program that opens the file has the same garment.
    fn reopened(&mut self) -> Result<Self, Fault> {
        let file = self.save();
        let mut other = Self::open(Some(file.clone()));
        if *other.engine.document() != *self.engine.document() {
            return fault("file", "opened again it is another document");
        }
        if other.save() != file {
            return fault("file", "saved again it is another file");
        }
        // Of a piece whose lines do not meet any more the table keeps the last outline, and says so.
        if !self.whole_pieces() {
            return Ok(other);
        }
        let (a, b) = (garment(self.view()), garment(other.view()));
        for (key, was) in &a {
            let is = b.get(key);
            let same = is.is_some_and(|is| {
                is.len() == was.len() && is.iter().zip(was).all(|(a, b)| (a - b).abs() < 0.05)
            });
            if !same {
                return fault("reopen", format!("{key}: {was:.2?}, opened again {is:.2?}"));
            }
        }
        if let Some(more) = b.keys().find(|k| !a.contains_key(*k)) {
            return fault("reopen", format!("{more} only when opened again"));
        }
        Ok(other)
    }

    /// The answer to "can it be put on?", if there is one.
    fn way_in(&self) -> Option<Entry> {
        let entry = self.engine.scene().pattern.entry().copied();
        entry.filter(|e| e.verdict != Verdict::Unknown)
    }

    /// After a tap on a garment that could be put on: it still can, or the check says that it cannot
    /// and what would do. `adds`: something is sewn on by the tap, and that is refused instead.
    fn shut(&self, before: Option<&Entry>, adds: bool) -> Result<(), Fault> {
        let worn = |e: &Entry| matches!(e.verdict, Verdict::Yes | Verdict::Just);
        let now = self.way_in().filter(|e| e.verdict == Verdict::No);
        let (Some(_), Some(now)) = (before.filter(|e| worn(e)), now) else {
            return Ok(());
        };
        // The table says it at once, beside the garment, with what to do.
        let told = now.remedy.is_some() || now.widen[0].is_some();
        if told && !adds {
            return Ok(());
        }
        fault(
            "shut",
            format!(
                "put on, it lets nobody in (told: {told}): {:?} {:?} needs {:.0}, has {:.0}",
                now.way, now.at, now.need_mm, now.have_mm
            ),
        )
    }

    /// A hem let down round the trunk that is narrower than the body where it hangs, and no warning of
    /// it. Read from the outlines and the tape round the body, not from the check of how it goes on.
    fn narrow(&self) -> Option<String> {
        let v = self.view();
        let warned = |w: &PrintWarning| matches!(w, PrintWarning::HemNarrow { .. });
        if self.engine.document().fabric == FabricPreset::Jersey
            || !v.slits.is_empty()
            || v.pieces.iter().any(|p| p.refused.is_some())
            || !self.whole_pieces()
            || self
                .engine
                .scene()
                .pattern
                .print_warnings()
                .iter()
                .any(warned)
        {
            return None;
        }
        let mut hems = self.hems_let_down().into_iter();
        let [have, need] = hems.find(|[have, need]| have + TAPE_MM < need + NO_ROOM_MM)?;
        Some(format!(
            "a hem let down is {have:.0} mm round a body of {need:.0}"
        ))
    }

    /// The hems let down round the trunk: how long each is, and the body where it hangs, mm.
    pub fn hems_let_down(&self) -> Vec<[f64; 2]> {
        let (scene, v) = (self.engine.scene(), self.view());
        let mut out = Vec::new();
        let mut hems: BTreeMap<u32, f64> = BTreeMap::new();
        for e in v.pieces.iter().flat_map(|p| &p.edges) {
            if e.hem && e.drop_mm > 0.0 && !e.gathered {
                hems.insert(e.curve.0, e.drop_mm);
            }
        }
        let body = &scene.body;
        let mut trunk = TrunkGirths::default();
        if !hems.is_empty() {
            let work = &mut PassageWorkspace::default();
            trunk.measure(body.asset(), body.skin_positions(), work);
        }
        for (curve, mm) in hems {
            // Where a piece was taken away a part of the line borders none, and what is left goes round
            // nothing.
            let bare = scene.pieces.mesh().is_some_and(|mesh| {
                let owned = |r: &u32| scene.pieces.region_owner(*r).is_some();
                let mut own = mesh.arcs.iter().filter(|a| a.curve == curve && !a.ignored);
                own.any(|arc| !arc.sides.iter().any(owned))
            });
            if bare {
                continue;
            }
            // The line as traced and the hem as cut, its mean height, how far from the middle it is.
            let (mut traced, mut cut, mut rise, mut on_body) = (0.0, 0.0, 0.0, 0.0);
            let (mut far, mut whole) = (0.0_f64, false);
            // Where the line is still a seam nothing hangs from it, and it is no part of the hem.
            let hangs = |p: &&mou_core::PatternPieceView| {
                p.edges.iter().any(|e| e.curve.0 == curve && e.hem)
            };
            for p in v.pieces.iter().filter(hangs) {
                let pattern = &scene.pattern;
                let (Some(mesh), Some(was), Some(is)) = (
                    pattern.mesh(p.id),
                    pattern.outline(p.id),
                    pattern.opened(p.id),
                ) else {
                    continue;
                };
                // Neither one of a pair nor a half that its centre ends.
                let views = self.engine.pieces_view().pieces.iter();
                let pair = views
                    .filter(|v| v.id == p.id)
                    .any(|v| v.copies == Copies::MirroredPair);
                whole |= !pair && !p.edges.iter().any(|e| e.curve.is_centre());
                let mut pos: Vec<DVec3> = Vec::new();
                mesh.positions(body.topology(), body.positions(), &mut pos);
                let arcs = mesh.rim_arcs.iter().zip(&was.edges);
                for (arc, _) in arcs.filter(|(_, e)| e.curve == curve) {
                    for k in arc.rim.clone() {
                        let n = mesh.rim.len();
                        let [a, b] = [k, k + 1].map(|k| pos[mesh.rim[k as usize % n] as usize]);
                        rise += a.distance(b) * a.y.midpoint(b.y);
                        on_body += a.distance(b);
                        far = far.max(a.x.abs());
                    }
                }
                let along = |of: &mou_pattern::outline::PatternPiece| -> f64 {
                    let on = of.edges.iter().filter(|e| e.curve == curve);
                    on.map(|e| e.len_mm).sum()
                };
                (traced, cut) = (traced + along(was), cut + along(is));
            }
            let y = rise / on_body;
            let Some(line) = trunk.at(y).filter(|tape| far < 0.25 * tape) else {
                continue;
            };
            // All round the body, or the half of it that is cut twice; else it is no whole hem. With the
            // two sides alike every piece that is not whole is a half: a line that dips may be as long as
            // the whole.
            let halves = self.engine.document().symmetry && !whole;
            let round = [1.0, 2.0].into_iter().filter(|n| !halves || *n > 1.0);
            let mut round = round.filter(|n| (0.85..1.25).contains(&(n * traced / line)));
            let (Some(times), Some(tape)) = (round.next(), trunk.at(y - mm)) else {
                continue;
            };
            let hips = trunk.below(y).map(|(_, b)| b).fold(0.0, f64::max);
            out.push([times * cut, tape.min(hips)]);
        }
        out
    }

    fn events(&mut self) -> Vec<Event> {
        let update = self.engine.write_update_json();
        let update = update.map(|j| serde_json::from_str::<UiUpdate>(j).expect("an update"));
        update.map(|u| u.events).unwrap_or_default()
    }

    fn print(&mut self) -> Result<(), Fault> {
        if !self.engine.guide_view().printable {
            return Ok(());
        }
        self.export(Vec::new())?;
        let (said, sheets) = sewing_steps::print(&mut self.engine);
        if let Err(wrong) = sewing_steps::read(&self.engine, &said, &sheets) {
            return fault("steps", wrong);
        }
        if std::env::var_os("MOU_WALK_SIZES").is_none() {
            return Ok(());
        }
        self.sizes()
    }

    /// Prints the sizes the UI lets one choose together, if there are some.
    pub fn sizes(&mut self) -> Result<(), Fault> {
        // As the UI offers them: with the size worn, each that goes with those chosen before it.
        let own = &self.engine.document().avatar.measurements;
        let Some(worn) = SizeRow::matching(&own.values()).map(|row| row.size) else {
            return Ok(());
        };
        self.send(Command::CheckSizes {});
        let mut checks: Vec<_> = self.engine.sizes_view().checks.iter().collect();
        checks.sort_by_key(|c| c.size != worn);
        let mut good: Vec<u32> = Vec::new();
        for c in checks.into_iter().filter(|c| c.state == SizeState::Ok) {
            if !good.iter().any(|size| c.apart.contains(size)) {
                good.push(c.size);
            }
        }
        if good.len() > 1 {
            self.export(good)
        } else {
            Ok(())
        }
    }

    fn export(&mut self, sizes: Vec<u32>) -> Result<(), Fault> {
        self.events();
        let rule = if sizes.is_empty() { "print" } else { "sizes" };
        let what = format!("ready, and does not print {sizes:?}");
        self.send(Command::ExportPdf {
            paper: Paper::A4,
            title: None,
            sizes: Box::new(sizes),
        });
        let pdf = self.engine.take_export();
        if pdf.starts_with(b"%PDF-") {
            return Ok(());
        }
        fault(rule, format!("{what}: {:?}", self.events()))
    }

    fn verdict(&self) -> Option<Verdict> {
        self.view().entry.as_ref().map(|e| e.verdict)
    }

    /// Whether the garment is known to go on or not, and whether through an opening undone.
    fn known(&self) -> (bool, bool) {
        let entry = self.view().entry.as_ref();
        let said = entry.filter(|e| format!("{:?}", e.verdict) != "Unknown");
        let undone = said.is_some_and(|e| format!("{:?}", e.way) == "Some(Undone)");
        (said.is_some(), undone)
    }

    /// The settings of the document on lines the table has, that it neither has nor refuses. Nothing
    /// while a piece cannot be laid flat: that is said, and the rest waits for it.
    fn hidden(&self) -> Vec<(&'static str, u32)> {
        let v = self.view();
        if v.pieces.iter().any(|p| p.edges.is_empty()) {
            return Vec::new();
        }
        let edges = &self.engine.document().edges;
        let (sewn_to, bands) = (edges.closures(), edges.bands());
        let mut asked: Vec<(&'static str, u32)> = Vec::new();
        asked.extend(sewn_to.iter().map(|(c, _)| ("zip", c.0)));
        asked.extend(sewn_to.slits().map(|(c, _)| ("slit", c.0)));
        asked.extend(sewn_to.pockets().map(|(c, _)| ("pocket", c.0)));
        asked.extend(bands.iter().map(|(c, _)| ("band", c.0)));
        asked.extend(bands.facings().map(|(c, _)| ("facing", c.0)));
        asked.extend(bands.collars().map(|(c, _)| ("collar", c.0)));
        asked.extend(bands.cuffs().map(|(c, _)| ("cuff", c.0)));
        asked.extend(bands.elastics().map(|(c, _)| ("elastic", c.0)));
        // One along a centre that is folded or open gives way to any other, and the tap said that it goes;
        // a line drawn on the centre is one too.
        let centred = |on: CurveId| {
            use PatternEdgeKind::{CentreOpen, Fold};
            let mut own = v.pieces.iter().flat_map(|p| &p.edges);
            on.is_centre() || own.any(|e| e.curve == on && matches!(e.kind, Fold | CentreOpen))
        };
        let flounce = edges.flounces().one().filter(|f| !centred(f.on));
        asked.extend(flounce.map(|f| ("flounce", f.on.0)));
        let (on, off) = (sewn(v, false), sewn(v, true));
        asked.retain(|own| {
            self.on_table(BODY, CurveId(own.1)) && !on.contains(own) && !off.contains(own)
        });
        asked
    }

    /// Does `step`, then looks at the rules.
    pub fn step(&mut self, step: &Step) -> Result<(), Fault> {
        let done = catch_unwind(AssertUnwindSafe(|| self.act(step)));
        match done {
            Ok(done) => done,
            Err(why) => {
                let said = why.downcast_ref::<String>().cloned();
                let said = said.or_else(|| why.downcast_ref::<&str>().map(ToString::to_string));
                fault("panic", said.unwrap_or_default())
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn act(&mut self, step: &Step) -> Result<(), Fault> {
        // With a pointer down every switch waits; a second pointer does not, nor does a file.
        let pointer = matches!(
            step,
            Step::Node(..) | Step::Bend(..) | Step::Stroke(..) | Step::Zone(..) | Step::Drag(..)
        );
        if self.engine.interaction().gesture_active && !pointer && *step != Step::Reopen {
            self.finish_gesture();
            self.mode(Mode::Pattern);
        }
        let ((_, undone), area) = (self.known(), self.worn_area());
        let undone_at = centres_undone(self.view());
        let own = self.with_area();
        let had = settings(&self.engine);
        if let Step::Size(size) = *step
            && !self.busy()
        {
            self.round_trip(size)?;
        }
        let lines = self.engine.document().lines.curve_count();
        let settled = !self.busy();
        let taken = match *step {
            Step::DeletePiece(piece) => Some(piece),
            _ => None,
        };
        let cloth = if taken.is_some() || !self.gone.is_empty() {
            self.cloth()
        } else {
            BTreeMap::new()
        };
        match *step {
            Step::Tap(kind, piece, curve) => self.tap(kind, piece, CurveId(curve))?,
            Step::Centre(kind, piece, curve) => self.centre(kind, piece, CurveId(curve))?,
            Step::Buttons(mm, piece, curve) => self.buttons(mm, piece, CurveId(curve))?,
            Step::Height(kind, curve, mm, open) => self.height(kind, CurveId(curve), mm, open),
            Step::Drag(what, piece, curve, out, along, open) => {
                self.drag(what, piece, CurveId(curve), [out, along], open);
            }
            Step::Margin(piece, curve, mm) => {
                let edge = key(piece, curve);
                self.edit(Edit::SetEdgeAllowance { edge, mm: Some(mm) });
            }
            Step::Drop(curve, mm) => {
                let curve = CurveId(curve);
                self.edit(Edit::SetCurveDrop { curve, mm });
            }
            Step::Gather(piece, curve) => {
                let edge = key(piece, curve);
                let on = !self.engine.document().edges.gathered(edge);
                self.edit(Edit::SetEdgeGathered { edge, on });
            }
            Step::Unspread(piece, curve) => {
                let edge = key(piece, curve);
                self.edit(Edit::SetEdgeSpread { edge, ratio: None });
            }
            Step::Size(size) => {
                let gesture = self.gesture();
                self.send(Command::ApplySize { size, gesture });
            }
            Step::Ease(mm) => self.edit(Edit::SetEase { mm }),
            Step::Form(amount) => self.edit(Edit::SetForm { amount }),
            Step::Fabric(k) => {
                let fabric = FabricPreset::ALL[k];
                self.edit(Edit::SetFabric { fabric });
            }
            Step::Measure(k, value_mm, open) => {
                let (key, gesture) = (Measurement::ALL[k], self.gesture());
                let edit = Edit::SetMeasurement { key, value_mm };
                self.send(Command::Edit {
                    edit,
                    gesture: Some(gesture),
                });
                if !open {
                    self.send(Command::EndGesture { gesture });
                }
            }
            Step::Mirror => {
                let on = !self.engine.document().symmetry;
                self.edit(Edit::SetSymmetry { on });
            }
            Step::Trace(k) => {
                self.mode(Mode::Lines);
                let line = RefLineKey::ALL[k];
                self.send(Command::TraceReference { line });
            }
            Step::Stroke(front, from, to) => {
                self.mode(Mode::Lines);
                self.send(Command::Deselect {});
                self.look(front);
                self.stroke(from.into(), to.into(), false);
            }
            Step::Node(node, x, y, open) => {
                let lines = &self.engine.document().lines;
                let own = lines.curves().find(|c| c.nodes.contains(&NodeId(node)));
                if let Some(curve) = own.map(|c| c.id) {
                    self.pull(curve, Some(NodeId(node)), Vec2::new(x, y), open);
                }
            }
            Step::Bend(curve, x, y) => self.pull(CurveId(curve), None, Vec2::new(x, y), false),
            Step::Soft(curve) => {
                let id = CurveId(curve);
                let own = self.engine.document().lines.curve(id).map(|c| c.kind);
                if let Some(own) = own {
                    let kind = match own {
                        CurveKind::Spline => CurveKind::Geodesic,
                        CurveKind::Geodesic => CurveKind::Spline,
                    };
                    self.mode(Mode::Lines);
                    self.edit(Edit::SetCurveKind { id, kind });
                }
            }
            Step::DeleteLine(curve) => {
                self.mode(Mode::Lines);
                self.send(Command::SelectCurve { id: CurveId(curve) });
                self.delete();
            }
            Step::DeleteNode(node) => {
                let lines = &self.engine.document().lines;
                let own = lines.curves().find(|c| c.nodes.contains(&NodeId(node)));
                if let Some(curve) = own.map(|c| c.id) {
                    self.pull(curve, Some(NodeId(node)), Vec2::ZERO, false);
                    self.delete();
                }
            }
            Step::DeletePiece(piece) => {
                self.mode(Mode::Pieces);
                self.send(Command::SelectPiece { id: PieceId(piece) });
                self.delete();
            }
            Step::Zone(front, at) => {
                self.mode(Mode::Pieces);
                self.look(front);
                let at = Vec2::from(at);
                self.stroke(at, at, false);
            }
            Step::Pair(piece) => {
                let id = PieceId(piece);
                let copies = match self.engine.document().mirrored.copies(id) {
                    Copies::One => Copies::MirroredPair,
                    Copies::MirroredPair => Copies::One,
                };
                self.edit(Edit::SetPieceCopies { id, copies });
            }
            Step::SewCentres(piece) => {
                let (piece, gesture) = (PieceId(piece), self.gesture());
                self.send(Command::SewCentres { piece, gesture });
            }
            // Where there is no switch the core takes it all the same: nobody sends it.
            Step::Flounce(curve) if !self.sewable(CurveId(curve)) => {}
            Step::Flounce(curve) => {
                let (gesture, curve) = (self.gesture(), CurveId(curve));
                let was = sewn(self.view(), false);
                let flounce = Some(FlounceSpec::FIRST);
                self.engine.submit(Command::SetFlounce {
                    curve,
                    flounce,
                    gesture,
                });
                self.send(Command::EndGesture { gesture });
                self.compare("a flounce sent", &was, None)?;
            }
            Step::Undo if self.engine.history().undo_steps() <= self.start.1 => {}
            Step::Undo => self.send(Command::Undo {}),
            Step::Redo => self.send(Command::Redo {}),
            Step::Reopen => {
                self.finish_gesture();
                let mut other = self.reopened()?;
                other.gesture = self.gesture;
                other.gone = std::mem::take(&mut self.gone);
                other.size = self.size;
                *self = other;
            }
        }
        self.mode(Mode::Pattern);
        if self.busy() {
            return Ok(());
        }
        self.no_cloth_back(step, &cloth)?;
        let there = |id: u32| self.engine.document().pieces.get(PieceId(id)).is_some();
        if let Some(piece) = taken.filter(|&id| !there(id)) {
            self.gone.extend(cloth.get(&piece).into_iter().flatten());
        }
        // To open one more centre takes no way in away: there the check may well be unsure.
        let tapped = matches!(step, Step::Tap(..) | Step::Buttons(..))
            || matches!(step, Step::Centre(kind, ..) if *kind != "open");
        let draws = matches!(step, Step::Trace(_) | Step::Stroke(..));
        // Nor to button one, with the others as they were; and an elastic says itself that it lets them in.
        let still = undone_at.is_subset(&centres_undone(self.view()));
        let more = matches!(step, Step::Buttons(..)) && still;
        let pulled_on = self.view().elastics.iter().any(|e| e.problem.is_none());
        self.rules(settled && tapped && undone && !more && !pulled_on)?;
        // The same lines on another body: no piece loses its area to another.
        let resized = matches!(
            step,
            Step::Size(_) | Step::Form(_) | Step::Ease(_) | Step::Measure(..)
        );
        if resized {
            self.keeps(&had)?;
        }
        // A print that is blocked says why.
        if settled && resized && self.engine.guide_view().printable {
            // Where a line does not reach the other any more the two are one piece, with the cloth of both.
            let whole = self.with_area();
            let mut now = self.engine.pieces_view().pieces.iter();
            let lost = |p: &&PieceView| {
                let PieceStatus::Twin { of } = p.status else {
                    return false;
                };
                let (had, of_had) = (own.get(&p.id.0), own.get(&of.0));
                let areas = had.zip(of_had).zip(whole.get(&of.0));
                areas.is_some_and(|((had, of_had), has)| *has < of_had + 0.5 * had)
            };
            if let Some(p) = now.find(lost) {
                return fault("twin", format!("piece {} is {:?}", p.id.0, p.status));
            }
        }
        let grown = self.engine.document().lines.curve_count() > lines;
        if settled && draws && grown && !self.opens() {
            let now = self.worn_area();
            let mut all = self.engine.pieces_view().pieces.iter();
            if now < area - LEFT_OUT_MM2 && all.all(|p| p.status == PieceStatus::Ok) {
                return fault(
                    "area",
                    format!(
                        "{:.0} cm² of {:.0} are gone",
                        (area - now) / 100.0,
                        area / 100.0
                    ),
                );
            }
        }
        if !self.engine.history().verify(self.engine.document()) {
            return fault("history", "it does not lead to the document");
        }
        Ok(())
    }

    fn busy(&self) -> bool {
        self.engine.history().open_gesture().is_some() || self.engine.interaction().gesture_active
    }

    fn finish_gesture(&mut self) {
        for up in std::mem::take(&mut self.up) {
            self.send(up);
        }
        if let Some(gesture) = self.engine.history().open_gesture() {
            self.send(Command::EndGesture { gesture });
        }
    }

    fn delete(&mut self) {
        let gesture = self.gesture();
        self.send(Command::DeleteSelection { gesture });
    }

    fn height(&mut self, kind: &str, curve: CurveId, mm: f64, open: bool) {
        if !sewn(self.view(), false).contains(&(
            match kind {
                "band" => "band",
                "cuff" => "cuff",
                "elastic" => "elastic",
                _ => "flounce",
            },
            curve.0,
        )) {
            return;
        }
        let gesture = self.gesture();
        for mm in [mm + 5.0, mm] {
            let cmd = match kind {
                "elastic" => {
                    let own = self.view().elastics.iter().find(|e| e.curve == curve);
                    // The slider goes from the narrowest there to the widest.
                    let [min, most] = own.map_or([mm, mm], |e| e.at.widths_mm());
                    let mm = Some(mm.clamp(min, most));
                    Command::SetElastic { curve, mm, gesture }
                }
                "band" => Command::Edit {
                    edit: Edit::SetBand {
                        curve,
                        mm: Some(mm),
                    },
                    gesture: Some(gesture),
                },
                "cuff" => Command::SetCuff {
                    curve,
                    mm: Some(mm),
                    gesture,
                },
                _ => Command::SetFlounce {
                    curve,
                    flounce: Some(FlounceSpec {
                        depth_mm: mm,
                        ..FlounceSpec::FIRST
                    }),
                    gesture,
                },
            };
            self.engine.submit(cmd);
            self.engine.process();
        }
        if !open {
            self.engine.submit(Command::EndGesture { gesture });
        }
        self.settle();
    }

    /// The rules of every step.
    fn rules(&mut self, undone: bool) -> Result<(), Fault> {
        let v = self.view();
        let hidden = self.hidden();
        if !hidden.is_empty() {
            return fault(
                "hidden",
                format!("asked, and nothing says it is not there: {hidden:?}"),
            );
        }
        let guide = self.engine.guide_view();
        if guide.printable != guide.missing.is_none() {
            return fault("guide", format!("{:?}", guide.missing));
        }
        for (k, seam) in v.seams.iter().enumerate() {
            let off = (seam.sewn_mm[1] - seam.sewn_mm[0]).abs();
            let off = off.max(seam.diff_mm.map_or(0.0, f64::abs));
            if off >= SEAM_MM && guide.printable {
                return fault("seam", format!("seam {k}, {seam:?}, is ready to print"));
            }
        }
        if let Some(narrow) = self.narrow() {
            return fault("narrow", narrow);
        }
        let all_there = self
            .engine
            .pieces_view()
            .pieces
            .iter()
            .all(|p| p.status == PieceStatus::Ok);
        // A tap that takes the way in away must say so; where only the measures counted, the check may
        // well be unsure after it. Unsure, it says with which zip the wearer surely gets in.
        let entry = self.view().entry.as_ref();
        let remedied = entry.is_some_and(|e| e.remedy.is_some());
        if undone && all_there && !self.known().0 && !remedied {
            return fault(
                "entry",
                "the opening is gone, and nothing is said of how to get in",
            );
        }
        Ok(())
    }

    /// The rules that take longer: undone and done again, opened again, printed.
    pub fn whole(&mut self) -> Result<(), Fault> {
        let done = catch_unwind(AssertUnwindSafe(|| {
            self.finish_gesture();
            self.mode(Mode::Pattern);
            self.undo_all()?;
            self.reopened()?;
            self.print()
        }));
        done.unwrap_or_else(|_| fault("panic", "undone, opened again or printed"))
    }
}

/// Known to go on: an unsure check says nothing of who is shut out.
fn wearable(verdict: Verdict) -> bool {
    matches!(verdict, Verdict::Yes | Verdict::Just | Verdict::Stretch)
}

struct Offer {
    on: bool,
    said: Lost,
    cmds: Vec<Command>,
    /// It takes the place of an elastic.
    instead: bool,
}

fn key(piece: u32, curve: u32) -> EdgeKey {
    EdgeKey {
        piece: PieceId(piece),
        curve: CurveId(curve),
    }
}

fn json(doc: &Document) -> String {
    serde_json::to_string(doc).expect("a document")
}

fn words(lost: Lost) -> String {
    let all = serde_json::to_value(lost).expect("words");
    let all = all.as_object().expect("a list").iter();
    let own: Vec<_> = all
        .filter(|(_, v)| **v == true)
        .map(|(k, _)| k.as_str())
        .collect();
    format!("[{}]", own.join(" "))
}

/// What a person sews: every edge, seam and thing sewn on, and whether it goes on.
fn garment(v: &PatternView) -> BTreeMap<String, Vec<f64>> {
    let mut out: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for p in &v.pieces {
        for e in &p.edges {
            let key = format!("edge {}/{} {:?}", p.id.0, e.curve.0, e.kind);
            let own = [e.len_mm, e.allowance_mm, e.drop_mm, e.spread];
            out.entry(key).or_default().extend(own);
        }
        if let Some(why) = p.refused {
            out.insert(format!("{} {why:?}", p.id.0), vec![]);
        }
    }
    out.insert(
        "seams".into(),
        vec![f64::from(u32::try_from(v.seams.len()).expect("few"))],
    );
    for off in [false, true] {
        for (kind, curve) in sewn(v, off) {
            out.insert(format!("{kind} {curve} off={off}"), vec![]);
        }
    }
    for (k, extra) in v.extras.iter().enumerate() {
        out.insert(format!("extra {k} {:?}", extra.kind), vec![extra.len_mm]);
    }
    if let Some(entry) = &v.entry {
        let key = format!("entry {:?} {:?}", entry.verdict, entry.way);
        out.insert(key, vec![entry.need_mm, entry.have_mm]);
    }
    out
}

/// Runs `steps` on the garment: the first rule broken, and after how many.
pub fn run(name: Option<&str>, steps: &[Step], all: bool) -> Option<(usize, Fault)> {
    let mut walk = Walk::new(name);
    for (k, step) in steps.iter().enumerate() {
        if let Err(fault) = walk.step(step) {
            return Some((k + 1, fault));
        }
    }
    if all && let Err(fault) = walk.whole() {
        return Some((steps.len(), fault));
    }
    None
}

/// The fewest of `steps` that break the same rule in the same way.
pub fn shortest(name: Option<&str>, steps: &[Step], broken: &Fault) -> (Vec<Step>, Fault) {
    let same = |steps: &[Step]| {
        let (done, fault) = run(name, steps, true)?;
        (fault.rule == broken.rule).then_some((done, fault))
    };
    let (mut steps, mut fault) = (steps.to_vec(), broken.clone());
    let mut size = (steps.len() / 2).max(1);
    loop {
        let (mut k, mut fewer) = (0, false);
        while k < steps.len() {
            let mut less = steps.clone();
            less.drain(k..(k + size).min(steps.len()));
            if let Some((done, now)) = same(&less) {
                less.truncate(done);
                (steps, fault, fewer) = (less, now, true);
            } else {
                k += size;
            }
        }
        if size == 1 && !fewer {
            return (steps, fault);
        }
        size = (size / 2).max(1);
    }
}
