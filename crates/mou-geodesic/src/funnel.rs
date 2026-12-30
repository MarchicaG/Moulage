//! Shortest path inside an unfolded strip: the funnel algorithm.
//!
//! The unfolded strip is a polygon without holes, cut into triangles by the
//! portals. The shortest path between two points inside it is a polyline that
//! bends only at vertices of its boundary, and it is found in one sweep over
//! the portals (Chazelle 1982; Lee and Preparata, "Euclidean shortest paths in
//! the presence of rectilinear barriers", 1984; the formulation with a deque
//! is the one of Hershberger and Snoeyink, "Computing minimum length paths of
//! a given homotopy class", 1994).
//!
//! **The funnel.** While sweeping, the shortest paths from the start to the
//! two ends of the current portal share a first stretch, up to a vertex called
//! the *apex*, and then split in two chains that never meet again: the
//! funnel. Each chain is the shortest path to its end of the portal, so it
//! wraps around boundary vertices of its own side: the left chain only turns
//! left, the right chain only turns right, and the region between them is
//! free of obstacles.
//!
//! **One step.** The next portal replaces one end, say the left one, with a
//! new vertex `p`. Walking the left chain backwards from its end, every
//! vertex at which the path to `p` would not turn left any more is dropped:
//! `p` sees past it. If the whole left chain goes and `p` lies beyond the
//! first edge of the right chain, the path to `p` wraps around the right
//! chain: its vertices, as long as `p` is on their far side, become the new
//! apex one after the other, and each is a bend of the final path. Every
//! vertex is added once and removed once: the sweep is linear in the number
//! of portals.
//!
//! **Exactness.** Every decision is the sign of an orientation determinant,
//! taken with the exact predicate of `mou-math`: the chains stay consistent
//! whatever the rounding. Three points in a line count as "no turn": the
//! vertex is dropped, and a path that passes exactly through a vertex without
//! bending does not get a bend there.

use glam::DVec2;
use mou_math::orient2d;

use crate::unfold::{Unfolded, index_u32};

/// A bend of the path: the vertex of the strip's boundary that is the left
/// (if `left`) or right end of portal `first`, the first portal it belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Corner {
    pub first: u32,
    pub left: bool,
}

impl Corner {
    /// Position of the corner in the unfolded strip.
    #[inline]
    pub(crate) fn position(self, flat: &Unfolded) -> DVec2 {
        if self.left {
            flat.left[self.first as usize]
        } else {
            flat.right[self.first as usize]
        }
    }
}

/// A point of the funnel.
#[derive(Debug, Clone, Copy)]
struct Item {
    point: DVec2,
    corner: Corner,
}

/// Reusable funnel. See the [module docs](self).
#[derive(Debug, Clone)]
pub(crate) struct Funnel {
    /// The funnel as a deque in a flat array: the left chain from its end
    /// (`lo`) back to the apex, then the right chain from the apex to its end
    /// (`hi`). The left side grows towards index 0.
    items: Vec<Item>,
    lo: usize,
    apex: usize,
    hi: usize,
}

impl Funnel {
    pub(crate) fn with_capacity(portals: usize) -> Self {
        Self {
            items: Vec::with_capacity(2 * portals + 3),
            lo: 0,
            apex: 0,
            hi: 0,
        }
    }

    /// Shortest path from `start` (a point of the first face of the strip) to
    /// `end` (a point of the last) inside the unfolded strip `flat`, which has
    /// at least one portal. Writes the bends of the path, in order, into
    /// `corners`: the path is the polyline `start`, bends, `end`.
    ///
    /// Total: any coordinates, NaN included, give some list of distinct
    /// vertices of the strip in increasing order along each side.
    pub(crate) fn run(
        &mut self,
        start: DVec2,
        end: DVec2,
        flat: &Unfolded,
        corners: &mut Vec<Corner>,
    ) {
        corners.clear();
        let portals = flat.left.len();
        // Never a real corner: only a filler for the two points that are not
        // vertices of the strip.
        let no_corner = Corner {
            first: u32::MAX,
            left: false,
        };
        // Each side gains at most one point per portal, and the left one more
        // for the end: starting in the middle neither end leaves the array.
        self.items.clear();
        self.items.resize(
            2 * portals + 3,
            Item {
                point: DVec2::ZERO,
                corner: no_corner,
            },
        );
        self.apex = portals + 1;
        self.lo = self.apex;
        self.hi = self.apex;
        self.items[self.apex] = Item {
            point: start,
            corner: no_corner,
        };

        for i in 0..portals {
            let first = index_u32(i);
            if flat.left_first[i] == first {
                let corner = Corner { first, left: true };
                self.add_left(flat.left[i], corner, corners);
            }
            if flat.right_first[i] == first {
                let corner = Corner { first, left: false };
                self.add_right(flat.right[i], corner, corners);
            }
        }
        // The end closes the funnel from either side: what is left of that
        // chain, from the apex to the end, is the last stretch of the path.
        self.add_left(end, no_corner, corners);
        for i in (self.lo + 1..self.apex).rev() {
            corners.push(self.items[i].corner);
        }
    }

    /// Replaces the left end of the funnel with `point`.
    fn add_left(&mut self, point: DVec2, corner: Corner, corners: &mut Vec<Corner>) {
        // Drop the vertices of the left chain the new point sees past: those
        // where the path would turn right, or not at all.
        while self.lo < self.apex
            && orient2d(
                self.items[self.lo + 1].point,
                self.items[self.lo].point,
                point,
            ) <= 0.0
        {
            self.lo += 1;
        }
        if self.lo == self.apex {
            // The left chain is gone: the point may be beyond the right
            // chain, strictly to the right of its first edge. Then the path
            // to it bends at that vertex, which becomes the apex.
            while self.apex < self.hi
                && orient2d(
                    self.items[self.apex].point,
                    self.items[self.apex + 1].point,
                    point,
                ) < 0.0
            {
                self.apex += 1;
                corners.push(self.items[self.apex].corner);
            }
            self.lo = self.apex;
        }
        self.lo -= 1;
        self.items[self.lo] = Item { point, corner };
    }

    /// Replaces the right end of the funnel with `point`: the mirror image of
    /// [`Funnel::add_left`].
    fn add_right(&mut self, point: DVec2, corner: Corner, corners: &mut Vec<Corner>) {
        while self.hi > self.apex
            && orient2d(
                self.items[self.hi - 1].point,
                self.items[self.hi].point,
                point,
            ) >= 0.0
        {
            self.hi -= 1;
        }
        if self.hi == self.apex {
            while self.apex > self.lo
                && orient2d(
                    self.items[self.apex].point,
                    self.items[self.apex - 1].point,
                    point,
                ) > 0.0
            {
                self.apex -= 1;
                corners.push(self.items[self.apex].corner);
            }
            self.hi = self.apex;
        }
        self.hi += 1;
        self.items[self.hi] = Item { point, corner };
    }

    /// Capacity of the buffer, for the test that nothing grows.
    #[cfg(test)]
    pub(crate) fn capacity(&self) -> usize {
        self.items.capacity()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds the flat strip of a polygon given as its portals (left, right).
    /// Consecutive portals must share one end, as in a strip of triangles.
    fn strip(portals: &[(DVec2, DVec2)]) -> Unfolded {
        let mut flat = Unfolded::with_capacity(portals.len());
        for (i, &(left, right)) in portals.iter().enumerate() {
            let this = index_u32(i);
            let (lf, rf) = if i == 0 {
                (this, this)
            } else if portals[i - 1].0 == left {
                (flat.left_first[i - 1], this)
            } else {
                assert_eq!(portals[i - 1].1, right, "portal {i} shares no end");
                (this, flat.right_first[i - 1])
            };
            flat.left.push(left);
            flat.right.push(right);
            flat.left_first.push(lf);
            flat.right_first.push(rf);
        }
        flat
    }

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    fn bends(start: DVec2, end: DVec2, flat: &Unfolded) -> Vec<DVec2> {
        let mut funnel = Funnel::with_capacity(flat.left.len());
        let mut corners = Vec::new();
        funnel.run(start, end, flat, &mut corners);
        corners.iter().map(|c| c.position(flat)).collect()
    }

    fn length(start: DVec2, bends: &[DVec2], end: DVec2) -> f64 {
        let mut total = 0.0;
        let mut previous = start;
        for &p in bends.iter().chain(std::iter::once(&end)) {
            total += previous.distance(p);
            previous = p;
        }
        total
    }

    /// A straight corridor along +x, walls at y = 1 (left) and y = -1 (right),
    /// zig-zag triangulation.
    fn corridor(n: u32) -> Vec<(DVec2, DVec2)> {
        let mut portals = vec![(v(0.0, 1.0), v(0.0, -1.0))];
        for i in 1..=n {
            let x = f64::from(i);
            let (left, _) = portals[portals.len() - 1];
            // Advance the right end, then the left end.
            portals.push((left, v(x, -1.0)));
            portals.push((v(x, 1.0), v(x, -1.0)));
        }
        portals
    }

    /// A corridor along +x, up to x = 4 between y = -1 and y = 1, that turns
    /// left around the corner (2, 1) and goes up between x = 2 and x = 4.
    /// A portal as (left end, right end).
    type RawPortal = ((f64, f64), (f64, f64));

    const LEFT_TURN: [RawPortal; 5] = [
        ((0.0, 1.0), (0.0, -1.0)),
        ((2.0, 1.0), (0.0, -1.0)),
        ((2.0, 1.0), (4.0, -1.0)),
        ((2.0, 1.0), (4.0, 3.0)),
        ((2.0, 5.0), (4.0, 3.0)),
    ];

    fn portals_of(raw: &[RawPortal]) -> Vec<(DVec2, DVec2)> {
        raw.iter()
            .map(|&((lx, ly), (rx, ry))| (v(lx, ly), v(rx, ry)))
            .collect()
    }

    #[test]
    fn a_straight_corridor_has_no_bends() {
        let flat = strip(&corridor(6));
        assert_eq!(bends(v(-0.5, 0.3), v(6.5, -0.4), &flat), []);
        assert_eq!(bends(v(-0.5, 0.9), v(6.5, 0.9), &flat), []);
    }

    #[test]
    fn a_single_portal_bends_only_when_missed() {
        let flat = strip(&[(v(0.0, 1.0), v(0.0, -1.0))]);
        assert_eq!(bends(v(-1.0, 0.0), v(1.0, 0.5), &flat), []);
        // Aiming above the left end: the path bends there.
        assert_eq!(bends(v(-1.0, 0.0), v(1.0, 3.0), &flat), [v(0.0, 1.0)]);
        // Below the right end.
        assert_eq!(bends(v(-1.0, 0.0), v(1.0, -3.0), &flat), [v(0.0, -1.0)]);
    }

    #[test]
    fn the_path_wraps_around_a_reflex_corner() {
        let mut portals = portals_of(&LEFT_TURN);
        portals.push((v(2.0, 5.0), v(4.0, 5.0)));
        let flat = strip(&portals);
        let (start, end) = (v(-1.0, 0.0), v(3.0, 6.0));
        let found = bends(start, end, &flat);
        assert_eq!(found, [v(2.0, 1.0)]);
        // Shorter than going through the middle of the turn.
        assert!(length(start, &found, end) < length(start, &[v(3.0, 0.0)], end));
    }

    /// After the left turn the corridor turns right around (4, 3) and goes on
    /// along +x between y = 3 and y = 5: one bend on each wall, in order.
    #[test]
    fn bends_on_both_sides_come_out_in_order() {
        let mut portals = portals_of(&LEFT_TURN);
        portals.push((v(6.0, 5.0), v(4.0, 3.0)));
        portals.push((v(6.0, 5.0), v(8.0, 3.0)));
        portals.push((v(8.0, 5.0), v(8.0, 3.0)));
        let flat = strip(&portals);
        let found = bends(v(-1.0, 0.0), v(9.0, 4.0), &flat);
        assert_eq!(found, [v(2.0, 1.0), v(4.0, 3.0)]);
    }

    /// The left wall is a convex arc that bulges into the corridor: the path
    /// hugs it, bending at every vertex between the two tangents. The answer
    /// is the lower convex hull of the arc and the two ends.
    #[test]
    fn the_path_hugs_a_convex_wall() {
        let n = 48_u32;
        // Lower quarter of the circle of radius 10 around (0, 10).
        let arc: Vec<DVec2> = (0..=n)
            .map(|i| {
                let a = std::f64::consts::PI * (1.25 + 0.5 * f64::from(i) / f64::from(n));
                v(10.0 * a.cos(), 10.0 + 10.0 * a.sin())
            })
            .collect();
        let right = v(0.0, -50.0);
        let portals: Vec<(DVec2, DVec2)> = arc.iter().map(|&p| (p, right)).collect();
        let flat = strip(&portals);
        let (start, end) = (v(-20.0, 4.0), v(20.0, 4.0));

        // Lower hull by Andrew's monotone chain; the points are sorted by x.
        let mut hull: Vec<DVec2> = Vec::new();
        for &p in std::iter::once(&start)
            .chain(&arc)
            .chain(std::iter::once(&end))
        {
            while hull.len() >= 2 && orient2d(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0
            {
                hull.pop();
            }
            hull.push(p);
        }
        let expected = &hull[1..hull.len() - 1];
        assert!(expected.len() > 10, "the test is meant to have many bends");
        assert_eq!(bends(start, end, &flat), expected);
    }

    /// The start, a vertex of the left wall and the end exactly in a line: no
    /// bend. One ulp higher and the vertex is in the way.
    #[test]
    fn exactly_collinear_vertices_are_not_bends() {
        let portals = [
            (v(1.0, 1.0), v(1.0, -1.0)),
            (v(2.0, 0.0), v(1.0, -1.0)),
            (v(2.0, 0.0), v(3.0, -1.0)),
        ];
        let flat = strip(&portals);
        assert_eq!(bends(v(0.0, 0.0), v(4.0, 0.0), &flat), []);
        assert_eq!(bends(v(0.0, -0.5), v(4.0, -0.5), &flat), []);
        let ulp = f64::from_bits(1);
        assert_eq!(bends(v(0.0, ulp), v(4.0, ulp), &flat), [v(2.0, 0.0)]);
        assert_eq!(bends(v(0.0, 0.5), v(4.0, 0.5), &flat), [v(2.0, 0.0)]);
    }

    #[test]
    fn nan_coordinates_do_not_panic() {
        let mut flat = strip(&corridor(4));
        flat.left[3] = DVec2::NAN;
        flat.left[4] = DVec2::NAN;
        flat.right[6] = DVec2::NAN;
        let _ = bends(v(-0.5, 0.0), v(4.5, 0.0), &flat);
        let _ = bends(DVec2::NAN, v(4.5, 0.0), &flat);
    }
}
