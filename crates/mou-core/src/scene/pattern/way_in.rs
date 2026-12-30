//! The zip a tap puts, on a garment that can be put on now (M10): a tap never makes it one that
//! cannot. A zip the user chooses takes the place of the opening the program found by itself (D116),
//! so one that is short, or far from the head, may leave no way in: the garment on the table is asked
//! what it would be with it.
//!
//! # How long
//!
//! The pattern is of all the sizes and a zip is as long at each, so one that just does at this size may
//! not do at another: 200 mm in the side of a skirt let a 44 in by 5 mm, and no 42. A zip closes a gap
//! the wearer must not have to fight, so **it is never the tightest place**: the one of a tap is as long
//! as asked if the wearer then gets in with room ([`Verdict::Yes`]), otherwise the shortest at which a
//! longer one gives no more room (within [`SPARE_MM`]), and a step more. A garment that is itself no
//! wider than the wearer stays just enough, whatever its zip.

use super::collars::FrontTrial;
use super::zip_lines::Cutting;
use super::{PatternInput, PatternScene};
use crate::closures::{CLOSURE_STEP_MM, Closure};
use crate::lines::CurveId;
use crate::scene::closures::ClosureSet;
use crate::scene::closures::track::FirstZip;
use crate::scene::entry::{Entry, JUST_ROOM_MM, Verdict};
use crate::update::ClosureProblem;

/// The longest zip that takes the place of one too short, in steps: 800 mm.
pub(super) const ZIP_STEPS: u32 = 80;

/// A zip that leaves this much less room than the longest is as good, mm.
const SPARE_MM: f64 = 5.0;

/// What to ask of the garment as it is: whether it could be put on with other openings.
#[derive(Clone, Copy)]
pub(super) enum WayIn<'a> {
    /// The front open so far.
    Front(FrontTrial),
    /// These closures, in place of its own.
    Closures(&'a ClosureSet),
}

/// The zip of a tap.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TapZip {
    pub first: FirstZip,
    /// It is covered by a fly.
    pub fly: bool,
}

impl TapZip {
    /// What is written in the document.
    pub fn closure(&self) -> Closure {
        let zip = self.first.closure;
        if self.fly { zip.covered() } else { zip }
    }
}

impl PatternScene {
    /// The zip a tap puts on `curve`: `plain_mm` long, or `fly_mm` with a fly, where that lets the wearer
    /// in. A zip that would shut the wearer out goes without the fly, then it is as long as the
    /// [module docs](self) say; where none does, [`ClosureProblem::ShutOut`]. `None` if the line is not
    /// sewn.
    pub(crate) fn zip_of_tap(
        &mut self,
        curve: CurveId,
        (plain_mm, fly_mm): (f64, Option<f64>),
        input: &PatternInput<'_>,
    ) -> Option<TapZip> {
        let zip = |scene: &mut Self, mm: f64, fly: bool| {
            let cutting = Cutting {
                copies: input.doc_mirrored,
                mirror: input.mirror,
            };
            let first = scene.first_zip(curve, mm, input.doc_edges.closures(), cutting)?;
            Some(TapZip { first, fly })
        };
        let asked = zip(self, fly_mm.unwrap_or(plain_mm), fly_mm.is_some())?;
        if asked.first.problem.is_some() {
            return Some(asked);
        }
        let Some(then) = self.entry_with(curve, asked.closure(), input) else {
            return Some(asked);
        };
        let lets_in = then.verdict != Verdict::No;
        if lets_in && (asked.fly || room(&then).is_none_or(f64::is_infinite)) {
            return Some(asked);
        }
        // One that leaves nothing to say of the way in is no way in.
        let good = |scene: &mut Self, mm: f64| {
            let zip = zip(scene, mm, false).filter(|z| z.first.problem.is_none())?;
            let then = scene.entry_with(curve, zip.closure(), input);
            let room = then.map_or(Some(f64::INFINITY), |e| room(&e))?;
            Some((zip, room))
        };
        if fly_mm.is_some()
            && let Some((plain, _)) = good(self, plain_mm)
        {
            return Some(plain);
        }
        let mm = |k: u32| f64::from(k) * CLOSURE_STEP_MM;
        let longer = if self.under_crotch(curve) {
            // No farther down than a fly.
            let front = |scene: &mut Self| scene.front_zip(input).and_then(|mm| good(scene, mm));
            (!lets_in).then(|| front(self)).flatten()
        } else if asked.first.down
            && let Some((_, most)) = good(self, mm(ZIP_STEPS))
        {
            let want = most - SPARE_MM;
            if room(&then).is_some_and(|room| room >= want) {
                return Some(asked);
            }
            // The longer it is the easier it gets, so it is found by halves.
            let (mut low, mut high) = (0, ZIP_STEPS);
            while high - low > 1 {
                let k = u32::midpoint(low, high);
                if good(self, mm(k)).is_some_and(|(_, room)| room >= want) {
                    high = k;
                } else {
                    low = k;
                }
            }
            good(self, mm((high + 1).min(ZIP_STEPS)))
        } else {
            None
        };
        let shut = TapZip {
            first: FirstZip {
                problem: Some(ClosureProblem::ShutOut),
                label_cm: 0,
                ..asked.first
            },
            fly: false,
        };
        let longer = longer.map(|(zip, _)| zip);
        Some(longer.unwrap_or(if lets_in { asked } else { shut }))
    }

    /// Whether the garment, if it can be put on now, still can with `closure` on `curve`; `true` where
    /// that cannot be said. Another zip beside those the user chose only opens more.
    pub(crate) fn lets_in(
        &mut self,
        curve: CurveId,
        closure: Closure,
        input: &PatternInput<'_>,
    ) -> bool {
        let then = self.entry_with(curve, closure, input);
        then.is_none_or(|e| e.verdict != Verdict::No)
    }

    /// What the check would say with `closure` on `curve`; `None` where [`PatternScene::lets_in`] has
    /// nothing to ask.
    fn entry_with(
        &mut self,
        curve: CurveId,
        closure: Closure,
        input: &PatternInput<'_>,
    ) -> Option<Entry> {
        let now = self.entry.as_ref()?.verdict;
        let doc = input.doc_edges.closures();
        if matches!(now, Verdict::No | Verdict::Unknown)
            || self.closures.chosen() && doc.get(curve).is_none()
        {
            return None;
        }
        let cutting = Cutting {
            copies: input.doc_mirrored,
            mirror: input.mirror,
        };
        self.try_closure((curve, closure), doc, cutting, input.body);
        let set = std::mem::take(&mut self.flies.trial.set);
        let then = self.check_entry(input, Some(WayIn::Closures(&set)));
        self.flies.trial.set = set;
        then
    }
}

/// How much room the way in leaves at its tightest, mm: without end where the wearer gets in at ease,
/// `None` where it is not known that he does. A skirt that goes over the head of a 54, just, does not
/// over that of a 38, whose hips are not so much wider than the shoulders: it is asked by the feet.
fn room(entry: &Entry) -> Option<f64> {
    let by_feet = entry.by_feet_mm.filter(|_| entry.verdict == Verdict::Just);
    let room = by_feet.unwrap_or(entry.have_mm - entry.need_mm);
    match entry.verdict {
        Verdict::Yes | Verdict::Stretch => Some(f64::INFINITY),
        Verdict::Just if room > JUST_ROOM_MM => Some(f64::INFINITY),
        Verdict::Just => Some(room),
        Verdict::No | Verdict::Unknown => None,
    }
}
