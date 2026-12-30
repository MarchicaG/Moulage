//! The ring of the edges of a piece, started from another of them.
//!
//! The rim of a piece starts at its smallest half-edge ([`crate::piece`]), which is a matter of the
//! mesh: at two sizes of one garment the same piece may start at two of its edges, and everything
//! that names an edge by its index then says another. [`Turns`] says from which edge each piece is
//! to start, and what holds such indices is turned by it: the same garment, bit for bit in its
//! points, with other numbers. A turn only: the order round the piece never changes, so it is never
//! a mirror.

/// Per piece, the edge that becomes edge 0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Turns {
    /// `[first, count]`: that edge and how many the piece has.
    of: Vec<[u32; 2]>,
}

impl Turns {
    /// From `[first, count]` of each piece, in the order of the seam table.
    pub fn new(of: Vec<[u32; 2]>) -> Self {
        Self { of }
    }

    /// Whether every piece stays as it is.
    pub fn none(&self) -> bool {
        self.of.iter().all(|&[first, _]| first == 0)
    }

    /// The edge piece `piece` starts from; 0 for one that is not there.
    pub fn first(&self, piece: u32) -> usize {
        self.of.get(piece as usize).map_or(0, |of| of[0] as usize)
    }

    /// The new index of edge `edge` of piece `piece`; one that is not there stays as it is.
    #[must_use]
    pub fn edge(&self, piece: u32, edge: u32) -> u32 {
        match self.of.get(piece as usize) {
            Some(&[first, count]) if edge < count && first < count => {
                (edge + (count - first)) % count
            }
            _ => edge,
        }
    }

    /// Writes the new index in `edge`, of piece `piece`.
    pub fn set(&self, piece: u32, edge: &mut u32) {
        *edge = self.edge(piece, *edge);
    }

    /// Turns `per_edge`, one value for each edge of piece `piece`; a list of another length stays.
    pub fn list<T>(&self, piece: u32, per_edge: &mut [T]) {
        if let Some(&[first, count]) = self.of.get(piece as usize)
            && per_edge.len() == count as usize
            && first < count
        {
            per_edge.rotate_left(first as usize);
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::DVec2;

    use super::*;
    use crate::outline::{PatternEdge, PatternPiece};
    use crate::piece::RimKind;

    /// A square whose sides have 1, 2, 1 and 3 segments, two of its points welded.
    fn square() -> PatternPiece {
        let corners = [[0.0, 0.0], [0.0, 8.0], [8.0, 8.0], [8.0, 0.0], [0.0, 0.0]];
        let corners = corners.map(DVec2::from_array);
        let mut out = PatternPiece::new();
        for (k, parts) in (0..).zip([1_u32, 2, 1, 3]) {
            let from = u32::try_from(out.points.len()).unwrap();
            let [a, b] = [corners[k as usize], corners[k as usize + 1]];
            let along = (0..parts).map(|i| a.lerp(b, f64::from(i) / f64::from(parts)));
            out.points.extend(along);
            out.edges.push(PatternEdge {
                arc: k,
                curve: k,
                kind: RimKind::Free,
                line: from..from + parts + 1,
                len_mm: 8.0,
            });
        }
        out.points.push(corners[4]);
        // A point of the body between two of the rim.
        out.rim_at = vec![0, 1, 1, 2, 3, 4, 5, 6];
        out.welds = vec![[0, 5], [2, 3]];
        out
    }

    #[test]
    fn a_turned_outline_is_the_same_from_another_edge() {
        let was = square();
        let count = was.points.len() - 1;
        for first in 0..4 {
            let mut now = was.clone();
            now.turn(first);
            assert_eq!(now.points.first(), now.points.last());
            assert_eq!(now.edges[0].line.start, 0);
            assert_eq!(now.edges[3].line.end as usize, count + 1);
            assert_eq!((now.rim_at[0], now.rim_at[count]), (0, 6));
            assert!(now.rim_at.is_sorted());
            for (k, edge) in was.edges.iter().enumerate() {
                let own = &now.edges[(k + 4 - first) % 4];
                assert_eq!(own.arc, edge.arc);
                assert_eq!(now.edge_points((k + 4 - first) % 4), was.edge_points(k));
            }
            let pairs = |p: &PatternPiece| {
                let order = |a: &DVec2, b: &DVec2| (a.x, a.y).partial_cmp(&(b.x, b.y)).unwrap();
                let mut out = Vec::new();
                for weld in &p.welds {
                    let mut at = weld.map(|q| p.points[q as usize]);
                    at.sort_by(order);
                    out.push(at);
                }
                out.sort_by(|a, b| order(&a[0], &b[0]));
                out
            };
            assert_eq!(pairs(&now), pairs(&was));
            now.turn((4 - first) % 4);
            assert_eq!(now, was);
        }
    }

    #[test]
    fn a_turn_is_one_of_the_ring() {
        let turns = Turns::new(vec![[0, 3], [2, 5]]);
        assert!(!turns.none());
        let edges: Vec<u32> = (0..6).map(|e| turns.edge(1, e)).collect();
        // Edge 5 is not there.
        assert_eq!(edges, [3, 4, 0, 1, 2, 5]);
        let mut list = ['a', 'b', 'c', 'd', 'e'];
        turns.list(1, &mut list);
        for (old, name) in (0..).zip(['a', 'b', 'c', 'd', 'e']) {
            assert_eq!(list[turns.edge(1, old) as usize], name);
        }
        assert_eq!((turns.edge(0, 2), turns.edge(7, 2)), (2, 2));
    }
}
