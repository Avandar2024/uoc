//! Compact immutable directed hex adjacency, without an external graph framework.
//! Node identity is HexId; CSR row indices are private and NOT interpreted as HexId values.
//! Edges can have dynamic, faction-specific costs; topology intentionally stores no weights.
pub use crate::error::TopologyError;
use std::sync::Arc;
use uoc_domain::{HexEdge, HexId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeighborArc {
    target_index: usize,
    edge: HexEdge,
}
impl NeighborArc {
    pub fn edge(&self) -> HexEdge {
        self.edge
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CsrTopology {
    nodes: Arc<[HexId]>,
    offsets: Arc<[usize]>,
    arcs: Arc<[NeighborArc]>,
}

impl CsrTopology {
    /// Structural validation ONLY. No guessed axial neighborhood or pathfinding rules.
    /// nodes strictly ascending; offsets length = nodes.len()+1; arcs per row have valid targets.
    pub fn from_parts(
        nodes: Vec<HexId>,
        offsets: Vec<usize>,
        arcs: Vec<(usize, HexEdge)>,
    ) -> Result<Self, TopologyError> {
        if nodes.windows(2).any(|x| x[0] >= x[1]) {
            return Err(TopologyError::NodeOrder);
        }
        if offsets.len() != nodes.len() + 1 {
            return Err(TopologyError::OffsetsLength);
        }
        if offsets.first().copied() != Some(0)
            || offsets.last().copied() != Some(arcs.len())
            || offsets.windows(2).any(|x| x[0] > x[1])
        {
            return Err(TopologyError::InvalidOffsets);
        }
        if arcs.iter().any(|(i, _)| *i >= nodes.len()) {
            return Err(TopologyError::InvalidTarget);
        }
        for (from_index, window) in offsets.windows(2).enumerate() {
            let row = &arcs[window[0]..window[1]];
            // Canonicalize externally by rejecting unordered or duplicate destination arcs.
            if row.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
                return Err(TopologyError::ArcOrder);
            }
            for (target, edge) in row {
                if HexEdge::new(nodes[from_index], nodes[*target]) != Some(*edge) {
                    return Err(TopologyError::InvalidEdge);
                }
            }
        }
        Ok(Self {
            nodes: nodes.into(),
            offsets: offsets.into(),
            arcs: arcs
                .into_iter()
                .map(|(target_index, edge)| NeighborArc { target_index, edge })
                .collect::<Vec<_>>()
                .into(),
        })
    }
    pub fn contains(&self, id: HexId) -> bool {
        self.nodes.binary_search(&id).is_ok()
    }
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    pub fn arc_count(&self) -> usize {
        self.arcs.len()
    }
    pub fn neighbors(&self, id: HexId) -> Option<impl Iterator<Item = (HexId, HexEdge)> + '_> {
        let i = self.nodes.binary_search(&id).ok()?;
        Some(
            self.arcs[self.offsets[i]..self.offsets[i + 1]]
                .iter()
                .map(move |arc| (self.nodes[arc.target_index], arc.edge)),
        )
    }
}

/// Build a compact topology from the *declared* map edges only.
/// Undirected edges become two directed arcs with the same undirected identity.
/// This deliberately does not synthesize adjacency from a coordinate convention.
impl crate::HexMap {
    pub fn to_topology(&self) -> Result<CsrTopology, TopologyError> {
        let nodes: Vec<HexId> = self.cells().keys().copied().collect();
        let index: std::collections::BTreeMap<HexId, usize> =
            nodes.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        let mut rows: Vec<Vec<(usize, HexEdge)>> = vec![Vec::new(); nodes.len()];
        for edge in self.edges().keys() {
            let from = *index.get(&edge.low).ok_or(TopologyError::InvalidTarget)?;
            let to = *index.get(&edge.high).ok_or(TopologyError::InvalidTarget)?;
            rows[from].push((to, *edge));
            rows[to].push((from, *edge));
        }
        let mut offsets = Vec::with_capacity(nodes.len() + 1);
        let mut arcs = Vec::new();
        offsets.push(0);
        for mut row in rows {
            row.sort_by_key(|(target, _)| *target);
            if row.windows(2).any(|pair| pair[0].0 == pair[1].0) {
                return Err(TopologyError::ArcOrder);
            }
            arcs.extend(row);
            offsets.push(arcs.len());
        }
        CsrTopology::from_parts(nodes, offsets, arcs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn csr_validates_and_exposes_only_existing_arcs() {
        let e = HexEdge::new(HexId(1), HexId(2)).unwrap();
        let g = CsrTopology::from_parts(
            vec![HexId(1), HexId(2)],
            vec![0, 1, 2],
            vec![(1, e), (0, e)],
        )
        .unwrap();
        assert_eq!(
            g.neighbors(HexId(1)).unwrap().collect::<Vec<_>>(),
            vec![(HexId(2), e)]
        );
        assert!(g.neighbors(HexId(3)).is_none());
        assert_eq!(g.arc_count(), 2);
    }
    #[test]
    fn csr_checks_offsets_before_slicing_rows() {
        let nodes = vec![HexId(7), HexId(91)];
        let edge = HexEdge::new(nodes[0], nodes[1]).unwrap();
        for (offsets, error) in [
            (vec![], TopologyError::OffsetsLength),
            (vec![0, 1], TopologyError::OffsetsLength),
            (vec![0, 0, 1, 1], TopologyError::OffsetsLength),
            (vec![1, 1, 1], TopologyError::InvalidOffsets),
            (vec![0, 0, 0], TopologyError::InvalidOffsets),
            (vec![0, usize::MAX, 1], TopologyError::InvalidOffsets),
        ] {
            assert_eq!(
                CsrTopology::from_parts(nodes.clone(), offsets, vec![(1, edge)]),
                Err(error)
            );
        }
        let empty = CsrTopology::from_parts(vec![], vec![0], vec![]).unwrap();
        assert_eq!((empty.node_count(), empty.arc_count()), (0, 0));
        assert!(empty.neighbors(HexId(0)).is_none());
    }

    #[test]
    fn csr_rejects_invalid_nodes_targets_and_duplicate_arcs() {
        let [a, b] = [HexId(7), HexId(91)];
        let edge = HexEdge::new(a, b).unwrap();
        for nodes in [vec![a, a], vec![b, a]] {
            assert_eq!(
                CsrTopology::from_parts(nodes, vec![0, 0, 0], vec![]),
                Err(TopologyError::NodeOrder)
            );
        }
        for (targets, error) in [
            (vec![2], TopologyError::InvalidTarget),
            (vec![usize::MAX], TopologyError::InvalidTarget),
            (vec![0], TopologyError::InvalidEdge),
            (vec![1, 1], TopologyError::ArcOrder),
        ] {
            let offsets = vec![0, targets.len(), targets.len()];
            let arcs = targets.into_iter().map(|target| (target, edge)).collect();
            assert_eq!(
                CsrTopology::from_parts(vec![a, b], offsets, arcs),
                Err(error)
            );
        }
    }

    #[test]
    fn sparse_ids_preserve_direction_and_distinguish_empty_from_absent_rows() {
        let [a, isolated, b] = [HexId(7), HexId(91), HexId(u32::MAX)];
        let edge = HexEdge::new(a, b).unwrap();
        let graph =
            CsrTopology::from_parts(vec![a, isolated, b], vec![0, 1, 1, 1], vec![(2, edge)])
                .unwrap();
        assert_eq!(graph.neighbors(a).unwrap().collect::<Vec<_>>(), [(b, edge)]);
        assert_eq!(graph.neighbors(isolated).unwrap().count(), 0);
        assert_eq!(graph.neighbors(b).unwrap().count(), 0);
        assert!(graph.neighbors(HexId(2)).is_none());
    }

    #[test]
    fn csr_rejects_ambiguous_ordering() {
        let e12 = HexEdge::new(HexId(1), HexId(2)).unwrap();
        let e13 = HexEdge::new(HexId(1), HexId(3)).unwrap();
        let got = CsrTopology::from_parts(
            vec![HexId(1), HexId(2), HexId(3)],
            vec![0, 2, 2, 2],
            vec![(2, e13), (1, e12)],
        );
        assert_eq!(got, Err(TopologyError::ArcOrder));
    }
    #[test]
    fn csr_rejects_fake_edges() {
        let wrong = HexEdge::new(HexId(1), HexId(3)).unwrap();
        assert_eq!(
            CsrTopology::from_parts(vec![HexId(1), HexId(2)], vec![0, 1, 1], vec![(1, wrong)]),
            Err(TopologyError::InvalidEdge)
        );
    }
}
