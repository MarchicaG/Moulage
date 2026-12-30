//! Which of two zips at one place of the garment is the upper one: trousers with a zip from the
//! waist and one at the ankle, both on the left side.
//!
//! Told by where the open stretches are on the body, not by the end of the line they start from,
//! which is how the line was drawn. Only of a zip that is wholly above or wholly under another at
//! the same place: alone it needs no word, and beside another neither would be right.

use super::{ClosureSet, ClosureWork, SAME_MM};
use crate::update::ClosureLevel;

impl ClosureWork {
    /// Fills [`ClosureSet::levels`] from the chains and the spans of `set`.
    pub(super) fn find_levels(&self, set: &mut ClosureSet) {
        let heights = |i: usize| self.heights(i, set.closures[i].span);
        let mut levels = std::mem::take(&mut set.levels);
        levels.clear();
        levels.extend(set.closures.iter().enumerate().map(|(i, c)| {
            if c.problem.is_some() {
                return None;
            }
            let [low, high] = heights(i);
            let (mut over, mut under) = (false, false);
            for (j, d) in set.closures.iter().enumerate() {
                // Those of its group are one zip with it.
                if d.problem.is_some() || d.group == c.group || d.place != c.place {
                    continue;
                }
                let [its_low, its_high] = heights(j);
                over |= low >= its_high - SAME_MM;
                under |= high <= its_low + SAME_MM;
            }
            match (over, under) {
                (true, false) => Some(ClosureLevel::Top),
                (false, true) => Some(ClosureLevel::Hem),
                _ => None,
            }
        }));
        set.levels = levels;
    }

    /// The lowest and the highest point on the body of the stretch `span` of chain `i`, mm. Along
    /// a seam the height is taken in proportion.
    fn heights(&self, i: usize, [from, to]: [f64; 2]) -> [f64; 2] {
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for link in &self.chains[self.ranges[i].clone()] {
            let [start, end] = link.at;
            if end <= from || start >= to {
                continue;
            }
            let [a, b] = link.spots.map(|p| p.y);
            for x in [from.max(start), to.min(end)] {
                let share = (x - start) / (end - start).max(SAME_MM);
                let y = a + share * (b - a);
                (low, high) = (low.min(y), high.max(y));
            }
        }
        [low, high]
    }
}
