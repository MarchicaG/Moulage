//! The fly of the trousers in the engine (M8, `docs/plans/M8-patta.md`): when a zip put on the
//! centre front is covered by one, and [`Command::SetFly`](crate::Command::SetFly). A fly is a zip
//! for everything else here ([`engine::zip`](super::zip)): the slider, the two taps that take it
//! away, the chip.

use super::Engine;
use crate::closures::{
    Closure, ClosureFrom, ClosureKind, FLY_OPEN_MAX_MM, FLY_OPEN_MIN_MM, FLY_OPEN_MM,
};
use crate::edit::GestureId;
use crate::event::RejectReason;
use crate::lines::CurveId;
use crate::scene::pattern::Cutting;
use crate::update::ClosureProblem;

/// **The switch.** Whether [`Command::SetZip`](crate::Command::SetZip) on a centre front that goes
/// under the crotch puts a fly, and the chip of the zip offers it. A garment saved with a plain zip
/// there keeps it.
pub(super) const ZIP_MAKES_FLY: bool = true;

impl Engine {
    /// Whether a zip put on `curve` is a fly without asking: see [`ZIP_MAKES_FLY`].
    pub(super) fn zip_makes_fly(&self, curve: CurveId) -> bool {
        ZIP_MAKES_FLY && takes_fly(curve) && self.scene.pattern.under_crotch(curve)
    }

    pub(super) fn has_fly(&self, curve: CurveId) -> bool {
        let own = self.doc.edges.closures().get(curve);
        own.is_some_and(|c| c.kind == ClosureKind::Fly)
    }

    /// The fly in the chip of the zip on `curve`: whether it has one. `None` where it is not offered,
    /// as where the wearer, who gets in with the zip as long as it is, would not with a fly.
    pub(super) fn fly_chip(&mut self, curve: CurveId) -> Option<bool> {
        let zip = self.doc.edges.closures().get(curve)?;
        if zip.kind == ClosureKind::Fly {
            return Some(true);
        }
        let offered = self.zip_makes_fly(curve) && self.lets_in(curve, covering(zip));
        offered.then_some(false)
    }

    /// [`Command::SetFly`](crate::Command::SetFly).
    #[inline(never)]
    pub(super) fn set_fly(&mut self, curve: CurveId, on: bool, gesture: GestureId) {
        if !takes_fly(curve) {
            self.reject(RejectReason::UnknownId, format!("no fly on {}", curve.0));
            return;
        }
        if on == self.has_fly(curve) {
            return;
        }
        let Some(zip) = self.doc.edges.closures().get(curve) else {
            if self.fly_held(curve) == Some(false) {
                let why = format!("no fly holds on {}", curve.0);
                self.reject(RejectReason::NoFly, why);
                return;
            }
            self.put_zip(curve, true, gesture);
            return;
        };
        let changed = if on {
            covering(zip)
        } else {
            Closure {
                kind: ClosureKind::Zip,
                ..zip
            }
        };
        if on && !self.lets_in(curve, changed) {
            let why = format!("nobody gets in with a fly on {}", curve.0);
            self.reject(RejectReason::NoFly, why);
            return;
        }
        if changed != zip {
            self.write_closure(curve, Some(changed), gesture);
        }
        self.end_gesture(gesture);
    }

    /// Whether the zip that [`Engine::put_zip`] would put on `curve`, which has none, holds as a fly;
    /// `None` if it would put none.
    fn fly_held(&mut self, curve: CurveId) -> Option<bool> {
        let zip = if let Some(remedy) = self.remedy_zip(curve) {
            let mut parts = remedy.parts.into_iter().flatten().flatten();
            let own = parts.find(|p| p.curve == curve)?;
            Closure {
                from: own.from,
                mm: own.mm,
                kind: ClosureKind::Zip,
            }
        } else {
            let tap = self.first_zip(curve, true)?;
            // Where no zip lets the wearer in a fly does not either, and the tap says so.
            let shut = tap.first.problem == Some(ClosureProblem::ShutOut);
            if tap.first.problem.is_some() && !shut {
                return None;
            }
            if !tap.fly {
                return Some(false);
            }
            tap.first.closure
        };
        let fly = zip.covered();
        if fly.kind != ClosureKind::Fly {
            return Some(false);
        }
        let mirror = self.mirror_on();
        let copies = if mirror {
            &self.copies
        } else {
            &self.doc.mirrored
        };
        let cutting = Cutting { copies, mirror };
        let (doc, body) = (self.doc.edges.closures(), &self.scene.body);
        let pattern = &mut self.scene.pattern;
        let problem = pattern.fly_problem((curve, fly), doc, cutting, body);
        Some(problem.is_none())
    }
}

/// Whether `curve` can have a fly at all. Whether its pieces hold there is [`Engine::fly_held`].
fn takes_fly(curve: CurveId) -> bool {
    curve == CurveId::CENTRE_FRONT
}

/// The fly that covers `zip`, as long as it is if a fly can be; `zip` itself if it is open from
/// the lower end.
fn covering(zip: Closure) -> Closure {
    if zip.from != ClosureFrom::Start {
        return zip;
    }
    let long = |mm: f64| mm.clamp(FLY_OPEN_MIN_MM, FLY_OPEN_MAX_MM);
    let mm = zip.mm.map_or(FLY_OPEN_MM, long);
    Closure {
        mm: Some(mm),
        ..zip
    }
    .covered()
}
