//! 2D pattern geometry and flattening.
//!
//! - [`piece`]: the mesh of a piece extracted from a cut region (D34).
//! - [`flatten`]: LSCM and ARAP flattening (D35).
//! - [`outline`]: the 2D outline of a piece (D37).
//! - [`seams`]: seams, darts and notches derived from shared lines (D36).
//! - [`rings`]: rings of free border across the seams (M8).
//! - [`band`]: a straight waistband for such a ring (M8).
//! - [`collar`]: the stand and the fall of a shirt collar (M10).
//! - [`facing`]: the facing of such a ring, cut from the garment (M8).
//! - [`pocket`]: the bag of a pocket in a seam (M8).
//! - [`fly`]: the facing, the shield and the topstitching of a fly (M8).
//! - [`flounce`]: the rings of a cascading flounce (M8).
//! - [`lap`]: the lap of a buttoned centre, its facing and its buttons (M8).
//! - [`allowance`]: seam allowances and the cutting line (D37).
//! - [`hem`]: lengthened hems (D37).
//! - [`fanned`]: a hem lengthened on a piece that is opened to a fan (M7).
//! - [`spread`]: opening an edge, for flare and gathering (D51).
//! - [`sheet`]: layout of the pieces on sheets (D38).
//! - [`strips`]: the strips that finish the borders, on the fabric the pieces leave.
#![forbid(unsafe_code)]

pub mod allowance;
pub mod band;
pub mod collar;
pub mod darts;
pub mod facing;
pub mod fanned;
pub mod flatten;
pub mod flounce;
pub mod fly;
pub mod hem;
pub mod interfacing;
pub mod lap;
pub mod outline;
pub mod piece;
pub mod pocket;
pub mod rings;
pub mod seams;
pub mod sheet;
pub mod spread;
pub mod strips;
pub mod turn;
