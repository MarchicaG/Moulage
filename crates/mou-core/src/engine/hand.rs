//! The cloth taken with the pointer in the body mode: whose the gesture is, the garment's or
//! the camera's, and what is held (D160).
//!
//! Which triangle is under the pointer is known by the GPU alone, some frames after it is
//! asked. A press of the tool with a garment drawn therefore belongs to nobody until the
//! answer: the view does not turn and the cloth does not move. Then either
//!
//! - the ray met the cloth with no skin before it: the cloth is taken, and pulled once the
//!   pointer has moved [`GRAB_MOVE_PX`] from the press; or
//! - it met nothing, or the body first: the camera turns by all the pointer did since the
//!   press, as if it had from the start.
//!
//! The view never turns and then changes its mind. A press released before the answer turns
//! the view or does nothing, by the same rule.
//!
//! A finger on the cloth turns the view as anywhere else, unless it rests there first: only a
//! press held still for [`REST_MS`] asks for the cloth. Until then, or until it moves by
//! [`TOUCH_MOVE_PX`], it is nobody's too. A mouse and a pen ask at once.
//!
//! An answer that does not come in [`ANSWER_FRAMES`] frames is a miss, and comes too late
//! after that. While the cloth is held the camera takes no zoom, orbit or pan.
//!
//! Nothing here is in the document, in the file or in the undo stack: the frame loop
//! ([`App`](crate::App)) reads [`Engine::cloth_hold`] and tells the solver.

use glam::{Vec2, Vec3};
use mou_math::Ray;
use mou_sim::grab::PickHit;
use mou_sim::sdf::SdfGrid;

use super::Engine;
use crate::command::{Mode, PointerDevice};
use crate::edit::GestureId;
use crate::update::HoverKind;
use crate::view::DragKind;

/// Whether the product lets the cloth be taken with the pointer. Off, a drag in the body mode
/// turns the view wherever it starts.
pub const DRAPE_GRAB: bool = true;

/// How far the pointer moves from the press before the cloth follows it, CSS px: a click
/// does not wake a garment at rest.
pub const GRAB_MOVE_PX: f32 = 3.0;

/// The same for a finger, which trembles: also how far it moves before it is a drag of the
/// view and not a press that rests.
pub const TOUCH_MOVE_PX: f32 = 8.0;

/// How long a finger rests on the cloth before it takes it, ms.
pub const REST_MS: f64 = 300.0;

/// Frames a press or a hover waits for the answer of the GPU before it goes on without.
pub const ANSWER_FRAMES: u32 = 30;

/// A frame counts for this much rest at most, ms: a pause of the page is no rest. Also what
/// one counts for when the time is not a number, or goes back.
const FRAME_REST_MS: f64 = 50.0;
const FRAME_MS: f64 = 1000.0 / 60.0;

/// The skin hides the cloth only if the ray enters it this much before the cloth, mm: the
/// cloth lies about 2 mm off the skin.
const SKIN_SLACK_MM: f32 = 6.0;
/// How deep in the skin the ray must go to have met it, mm.
const SKIN_DEPTH_MM: f32 = 1.0;
/// The least the walk along a ray moves, mm.
const WALK_MM: f32 = 1.0;

/// A ray whose first triangle of the garment the engine wants to know.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClothRay {
    /// Goes back with the answer ([`Engine::answer_cloth_ray`]).
    pub tag: u64,
    pub origin: Vec3,
    /// Unit length.
    pub direction: Vec3,
}

/// The cloth held by the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClothHold {
    /// Another one is another grab.
    pub id: u64,
    pub hit: PickHit,
    /// The point taken, where it was taken, mm.
    pub point: Vec3,
    /// Where the pointer wants it: under it, on the plane through `point` that faces the
    /// camera.
    pub wanted: Vec3,
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    /// A finger that rests for so long, ms: not asked before [`REST_MS`].
    Resting(f64),
    /// The ray waits to be asked.
    Waiting,
    /// Its answer is on its way.
    Asked,
    /// The cloth is held; it follows the pointer once it `moved`.
    Held {
        hit: PickHit,
        point: Vec3,
        moved: bool,
    },
}

#[derive(Clone, Copy, Debug)]
struct Press {
    gesture: GestureId,
    ray: Ray,
    start: Vec2,
    at: Vec2,
    /// How far from `start` the pointer moves before it means it, CSS px.
    reach: f32,
    released: bool,
    stage: Stage,
    /// Frames spent waiting for the answer.
    waited: u32,
    id: u64,
}

/// The pointer over the garment. See the [module docs](self).
#[derive(Debug, Default)]
pub(super) struct Hand {
    /// The revision of the garment the frame loop can take, if one is drawn.
    garment: Option<u64>,
    press: Option<Press>,
    /// Where a hovering pointer is, not asked yet.
    hover: Option<Vec2>,
    /// A pointer hovers: an answer for one that left says nothing.
    hovering: bool,
    /// The ray on its way, and whether it is of the press.
    asked: Option<(ClothRay, bool)>,
    /// Frames since the ray of a hover was asked.
    hover_waited: u32,
    /// The time of the last frame, ms.
    last_ms: Option<f64>,
    tags: u64,
}

impl Hand {
    /// The cloth is held, pulled or not yet.
    pub(super) fn holds(&self) -> bool {
        self.press
            .is_some_and(|p| matches!(p.stage, Stage::Held { .. }))
    }

    /// The cloth follows the pointer.
    pub(super) fn pulls(&self) -> bool {
        self.press
            .is_some_and(|p| matches!(p.stage, Stage::Held { moved: true, .. }))
    }

    pub(super) fn stop_hover(&mut self) {
        self.hover = None;
        self.hovering = false;
    }
}

/// Whether `ray` enters the skin of `field` well before `t`, mm along it.
fn skin_before(field: &SdfGrid, ray: &ClothRay, t: f32) -> bool {
    if field.is_empty() {
        return false;
    }
    let end = t - SKIN_SLACK_MM;
    let mut at = 0.0_f32;
    // Not a number ends the walk too.
    while at < end {
        let (distance, _) = field.sample_slope(ray.origin + at * ray.direction);
        if distance < -SKIN_DEPTH_MM {
            return true;
        }
        at += distance.max(WALK_MM);
    }
    false
}

impl Engine {
    /// The garment that can be taken, by its revision; `None` without one drawn, or on a
    /// device that is gone. Told by the frame loop in every frame. Another one than before
    /// lets go of what was held.
    pub fn set_cloth_in_reach(&mut self, garment: Option<u64>) {
        if self.hand.garment == garment {
            return;
        }
        self.hand.garment = garment;
        if self.hand.holds() {
            self.drop_cloth();
        } else if garment.is_none() {
            // Nobody will answer: the gesture is the camera's.
            self.press_misses();
        }
        if garment.is_none() {
            self.hand.stop_hover();
            self.hand.asked = None;
            self.unhover_cloth();
        }
    }

    /// The next ray to ask the garment, if one waits and none is on its way: the frame loop
    /// takes it when it can ask, and gives the answer to [`Engine::answer_cloth_ray`]. A
    /// press goes before a hover.
    pub fn take_cloth_ray(&mut self) -> Option<ClothRay> {
        if self.hand.asked.is_some() || self.hand.garment.is_none() {
            return None;
        }
        let waiting = self
            .hand
            .press
            .as_mut()
            .filter(|p| matches!(p.stage, Stage::Waiting));
        let (ray, press) = if let Some(press) = waiting {
            press.stage = Stage::Asked;
            (press.ray, true)
        } else {
            (self.pointer_ray(self.hand.hover?), false)
        };
        self.hand.hover = None;
        self.hand.tags += 1;
        let ray = ClothRay {
            tag: self.hand.tags,
            origin: ray.origin.into(),
            direction: ray.dir.into(),
        };
        self.hand.asked = Some((ray, press));
        self.hand.hover_waited = 0;
        Some(ray)
    }

    /// What the ray `tag` met of the garment: `None` for nothing, or when it could not be
    /// asked. An answer to another ray than the last one taken changes nothing.
    pub fn answer_cloth_ray(&mut self, tag: u64, hit: Option<PickHit>) {
        let Some((ray, press)) = self.hand.asked.take_if(|(ray, _)| ray.tag == tag) else {
            return;
        };
        let hit = self.seen(&ray, hit);
        if press {
            self.answer_press(hit);
        } else if self.hand.hovering && self.pointer_gesture.is_none() {
            self.answer_hover(hit);
        }
    }

    /// Lets go of the cloth held, if any: the rest of the gesture does nothing.
    pub fn drop_cloth(&mut self) {
        if self.hand.holds() {
            self.hand.press = None;
            self.unhover_cloth();
        }
    }

    /// The gesture and the hover on the garment end here, whatever they were.
    pub(super) fn forget_hand(&mut self) {
        self.hand.press = None;
        self.hand.stop_hover();
        self.unhover_cloth();
    }

    /// A frame goes by, at `now_ms` of the display, after its commands: a finger that rested
    /// long enough asks for the cloth, and an answer that does not come is not waited for any
    /// more. Told by the frame loop.
    pub fn tick_cloth(&mut self, now_ms: f64) {
        let last = self.hand.last_ms.replace(now_ms);
        let elapsed = last
            .map(|last| now_ms - last)
            .filter(|dt| *dt >= 0.0)
            .map_or(FRAME_MS, |dt| dt.min(FRAME_REST_MS));
        if let Some((_, false)) = self.hand.asked {
            self.hand.hover_waited += 1;
            if self.hand.hover_waited >= ANSWER_FRAMES {
                self.hand.asked = None;
                self.unhover_cloth();
            }
        }
        let Some(press) = &mut self.hand.press else {
            return;
        };
        match &mut press.stage {
            Stage::Resting(rested) => {
                *rested += elapsed;
                if *rested >= REST_MS {
                    press.stage = Stage::Waiting;
                }
            }
            Stage::Waiting | Stage::Asked => {
                press.waited += 1;
                if press.waited >= ANSWER_FRAMES {
                    // Its answer, if it comes, finds nobody.
                    self.hand.asked = None;
                    self.press_misses();
                }
            }
            Stage::Held { .. } => {}
        }
    }

    /// The cloth held, once the pointer pulls it.
    pub fn cloth_hold(&self) -> Option<ClothHold> {
        let press = self.hand.press.as_ref()?;
        let Stage::Held {
            hit,
            point,
            moved: true,
        } = press.stage
        else {
            return None;
        };
        let ray = self.pointer_ray(press.at);
        let (origin, dir) = (Vec3::from(ray.origin), Vec3::from(ray.dir));
        let forward = self.view.camera().forward();
        let along = dir.dot(forward);
        let wanted = if along > 1e-2 {
            origin + dir * ((point - origin).dot(forward) / along)
        } else {
            point
        };
        Some(ClothHold {
            id: press.id,
            hit,
            point,
            wanted,
        })
    }

    fn pointer_ray(&self, at: Vec2) -> Ray {
        let viewport = self.view.viewport().size_css();
        self.view.camera().pixel_ray(at, viewport)
    }

    /// A press of the tool in the body mode: the hand's until it is known what is under it.
    /// `false` when there is no garment to take, and the gesture is the camera's.
    pub(super) fn hand_down(
        &mut self,
        gesture: GestureId,
        device: PointerDevice,
        at: Vec2,
    ) -> bool {
        self.hand.stop_hover();
        if self.interaction.mode != Mode::Body
            || self.hand.garment.is_none()
            || !self.garment_drawn()
        {
            return false;
        }
        let (stage, reach) = match device {
            PointerDevice::Touch => (Stage::Resting(0.0), TOUCH_MOVE_PX),
            PointerDevice::Mouse | PointerDevice::Pen => (Stage::Waiting, GRAB_MOVE_PX),
        };
        self.hand.tags += 1;
        self.hand.press = Some(Press {
            gesture,
            ray: self.pointer_ray(at),
            start: at,
            at,
            reach,
            released: false,
            stage,
            waited: 0,
            id: self.hand.tags,
        });
        true
    }

    pub(super) fn hand_move(&mut self, gesture: GestureId, at: Vec2) {
        if let Some(press) = self.hand.press.as_mut().filter(|p| p.gesture == gesture) {
            press.at = at;
            let rests = matches!(press.stage, Stage::Resting(_));
            if rests && at.distance(press.start) >= press.reach {
                self.press_misses();
            } else {
                self.pull_if_moved();
            }
        }
    }

    /// Another press begins: the one before, if it still waits, is the camera's, and what it
    /// did is not lost.
    pub(super) fn settle_press(&mut self) {
        self.drop_cloth();
        self.press_misses();
    }

    /// The release of `gesture`; whether the hand held the cloth.
    pub(super) fn hand_up(&mut self, gesture: GestureId) -> bool {
        let Some(press) = self.hand.press.as_mut().filter(|p| p.gesture == gesture) else {
            return false;
        };
        match press.stage {
            Stage::Held { .. } => {
                self.drop_cloth();
                true
            }
            // A tap of a finger.
            Stage::Resting(_) => {
                self.hand.press = None;
                false
            }
            Stage::Waiting | Stage::Asked => {
                press.released = true;
                false
            }
        }
    }

    pub(super) fn hand_cancel(&mut self, gesture: GestureId) {
        if self.hand.press.is_some_and(|p| p.gesture == gesture) {
            self.hand.press = None;
            self.unhover_cloth();
        }
    }

    /// A pointer hovers in the body mode: the garment is asked whether it is over it.
    pub(super) fn hand_hover(&mut self, at: Vec2) {
        if self.hand.garment.is_some() && self.garment_drawn() {
            self.hand.hover = Some(at);
            self.hand.hovering = true;
        }
    }

    fn unhover_cloth(&mut self) {
        if self.interaction.hover == HoverKind::Cloth {
            self.interaction.hover = HoverKind::None;
        }
    }

    /// `hit`, unless the ray meets the skin before it: an arm before the skirt.
    fn seen(&self, ray: &ClothRay, hit: Option<PickHit>) -> Option<PickHit> {
        let hit = hit?;
        let hidden = self
            .scene
            .drape
            .field()
            .is_some_and(|field| skin_before(field, ray, hit.t));
        (!hidden).then_some(hit)
    }

    fn answer_hover(&mut self, hit: Option<PickHit>) {
        self.interaction.hover = if hit.is_some() {
            HoverKind::Cloth
        } else {
            HoverKind::None
        };
    }

    fn answer_press(&mut self, hit: Option<PickHit>) {
        let Some(press) = self.hand.press.filter(|p| matches!(p.stage, Stage::Asked)) else {
            return;
        };
        let Some(hit) = hit else {
            self.press_misses();
            return;
        };
        if press.released {
            self.hand.press = None;
            return;
        }
        let point = Vec3::from(press.ray.at(hit.t));
        if let Some(press) = &mut self.hand.press {
            press.stage = Stage::Held {
                hit,
                point,
                moved: false,
            };
        }
        self.interaction.hover = HoverKind::Cloth;
        self.pull_if_moved();
    }

    /// Nothing to take under the press: the camera turns by what the pointer did so far, and
    /// goes on with it.
    fn press_misses(&mut self) {
        let Some(press) = self.hand.press.take() else {
            return;
        };
        self.unhover_cloth();
        self.view
            .drag_start(press.gesture, Some(DragKind::Orbit), press.start);
        self.view.drag_move(press.gesture, press.at);
        if press.released {
            self.view.drag_end(press.gesture);
        }
    }

    /// The cloth held follows the pointer once it moved by its reach: a garment at rest wakes.
    fn pull_if_moved(&mut self) {
        let Some(press) = &mut self.hand.press else {
            return;
        };
        let far = press.at.distance(press.start) >= press.reach;
        if let Stage::Held { moved, .. } = &mut press.stage
            && !*moved
            && far
        {
            *moved = true;
            self.scene.drape.request_wake();
            self.refresh_drape_state();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3A;

    /// The field of a cube of 200 mm round the origin.
    fn cube() -> SdfGrid {
        let corner = |i: u32| {
            let side = |bit: u32| if i >> bit & 1 == 1 { 100.0 } else { -100.0 };
            Vec3A::new(side(0), side(1), side(2))
        };
        let corners: Vec<Vec3A> = (0..8).map(corner).collect();
        let triangles = [
            [0, 2, 1],
            [1, 2, 3],
            [4, 5, 6],
            [5, 7, 6],
            [0, 1, 4],
            [1, 5, 4],
            [2, 6, 3],
            [3, 6, 7],
            [0, 4, 2],
            [2, 4, 6],
            [1, 3, 5],
            [3, 7, 5],
        ];
        SdfGrid::build(&corners, &triangles)
    }

    fn towards(x: f32) -> ClothRay {
        ClothRay {
            tag: 1,
            origin: Vec3::new(x, 0.0, 2000.0),
            direction: Vec3::NEG_Z,
        }
    }

    #[test]
    fn the_skin_hides_the_cloth_behind_it_and_not_the_one_on_it() {
        let field = cube();
        // The near face is 1900 mm from the eye.
        assert!(!skin_before(&field, &towards(3.0), 1898.0), "on the skin");
        assert!(!skin_before(&field, &towards(3.0), 1902.0), "just in it");
        assert!(skin_before(&field, &towards(3.0), 2102.0), "behind it");
        assert!(!skin_before(&field, &towards(140.0), 2102.0), "beside it");
        assert!(!skin_before(&SdfGrid::new(), &towards(3.0), 2102.0));
        assert!(!skin_before(&field, &towards(3.0), f32::NAN));
    }

    #[test]
    fn without_a_garment_a_press_is_the_cameras_and_nothing_is_asked() {
        let mut engine = Engine::default();
        engine.interaction.mode = Mode::Body;
        assert!(!engine.hand_down(GestureId(1), PointerDevice::Mouse, Vec2::ONE));
        engine.set_cloth_in_reach(Some(1));
        engine.hand_hover(Vec2::ONE);
        assert!(!engine.hand_down(GestureId(1), PointerDevice::Mouse, Vec2::ONE));
        assert_eq!(engine.take_cloth_ray(), None);
        assert_eq!(engine.cloth_hold(), None);
    }
}
