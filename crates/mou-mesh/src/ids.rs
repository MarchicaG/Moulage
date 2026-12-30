//! Typed indices into a [`Topology`](crate::Topology).
//!
//! Plain `u32` newtypes without generations: a topology never changes after
//! it is built (decision D16), so an index can never refer to a recycled slot.

/// Index of a vertex, `0..vertex_count`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct VertexId(pub u32);

/// Index of a triangle, `0..face_count`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct FaceId(pub u32);

/// Index of a half-edge: `3 * face + corner`.
///
/// The half-edge at corner `c` of a face runs from the face's vertex `c` to its
/// vertex `(c + 1) % 3`, so the face is on its left when seen from outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct HalfEdgeId(pub u32);

/// An undirected edge, named by the smaller of its two twin half-edges (by its
/// only half-edge on the boundary).
///
/// Edge ids are therefore *not* dense: they are a subset of `0..3 * face_count`.
/// An array indexed by edge must have one slot per half-edge.
///
/// The edge has a direction, the one of that half-edge: a parameter `t` along
/// the edge is 0 at its origin and 1 at its destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct EdgeId(pub u32);

macro_rules! display_as_number {
    ($($id:ident),*) => {$(
        impl std::fmt::Display for $id {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(f)
            }
        }
    )*};
}
display_as_number!(VertexId, FaceId, HalfEdgeId, EdgeId);

impl VertexId {
    /// The id as an array index.
    #[inline]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

impl FaceId {
    /// The id as an array index.
    #[inline]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

impl HalfEdgeId {
    /// The id as an array index.
    #[inline]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// The face this half-edge belongs to.
    #[inline]
    pub const fn face(self) -> FaceId {
        FaceId(self.0 / 3)
    }

    /// The corner of the face this half-edge starts from: 0, 1 or 2.
    #[inline]
    pub const fn corner(self) -> u8 {
        // The remainder is below 3.
        #[allow(clippy::cast_possible_truncation)]
        {
            (self.0 % 3) as u8
        }
    }

    /// The next half-edge around the face, counter-clockwise.
    #[inline]
    #[must_use]
    pub const fn next(self) -> Self {
        if self.0 % 3 == 2 {
            Self(self.0 - 2)
        } else {
            Self(self.0 + 1)
        }
    }

    /// The previous half-edge around the face.
    #[inline]
    #[must_use]
    pub const fn prev(self) -> Self {
        if self.0.is_multiple_of(3) {
            Self(self.0 + 2)
        } else {
            Self(self.0 - 1)
        }
    }
}

impl EdgeId {
    /// The id as an array index (into an array with one slot per half-edge).
    #[inline]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// The half-edge that names this edge and gives it its direction.
    #[inline]
    pub const fn halfedge(self) -> HalfEdgeId {
        HalfEdgeId(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_and_prev_stay_in_the_face() {
        for f in [0_u32, 1, 7, 1000] {
            for c in 0..3_u8 {
                let h = HalfEdgeId(3 * f + u32::from(c));
                assert_eq!(h.face(), FaceId(f));
                assert_eq!(h.corner(), c);
                assert_eq!(h.next().face(), FaceId(f));
                assert_eq!(h.next().corner(), (c + 1) % 3);
                assert_eq!(h.next().next().next(), h);
                assert_eq!(h.prev(), h.next().next());
                assert_eq!(h.prev().next(), h);
            }
        }
    }

    #[test]
    fn prev_of_the_last_half_edge_does_not_overflow() {
        // 3 * face + corner with the largest face a topology can hold.
        let h = HalfEdgeId(u32::MAX - 3);
        assert_eq!(h.corner(), 0);
        assert_eq!(h.prev(), HalfEdgeId(u32::MAX - 1));
        assert_eq!(h.prev().next(), h);
    }
}
