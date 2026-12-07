//! Certificates for the complete supply field over a fixed directed graph and policy.
//!
//! The producer searches; the checker only replays provenance and checks closure.
//! All indices in a certificate are checked before use.

use std::collections::{BTreeMap, HashMap, VecDeque, hash_map::Entry};

use uoc_domain::HexId;
use uoc_kernel::supply::field_reach;
use uoc_numerics::scalar::MovementPoints;
use uoc_spatial::topology::CsrTopology;

use crate::LogisticsError;
use crate::supply_frontier::prune_for_candidate;
use crate::supply_label::{SupplyLabel, SupplyStep};
use crate::supply_search::{SupplyFieldValue, SupplyStepPolicy};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupplyWitnessOrigin {
    Seed(usize),
    EarlierLabel(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupplyWitnessLabel {
    pub hex: HexId,
    pub label: SupplyLabel,
    pub origin: SupplyWitnessOrigin,
}

/// A sparse global result certificate. All indices refer to `labels`.
///
/// `seed_covers` is in input order. `edge_covers` has one entry per successful
/// outgoing step of a frontier label, in frontier order and then CSR row order.
/// Omitted graph positions are unreachable if the certificate checks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SupplyCertificate {
    pub labels: Vec<SupplyWitnessLabel>,
    pub frontier: Vec<usize>,
    pub seed_covers: Vec<usize>,
    pub edge_covers: Vec<usize>,
}

type ResolvedRow = Vec<(HexId, SupplyStep)>;

struct ResolvedRows<'a> {
    topology: &'a CsrTopology,
    policy: &'a dyn SupplyStepPolicy,
    rows: HashMap<HexId, ResolvedRow>,
}

impl<'a> ResolvedRows<'a> {
    fn new(topology: &'a CsrTopology, policy: &'a dyn SupplyStepPolicy) -> Self {
        Self {
            topology,
            policy,
            rows: HashMap::new(),
        }
    }

    fn at(&mut self, from: HexId) -> Result<&[(HexId, SupplyStep)], LogisticsError> {
        Ok(match self.rows.entry(from) {
            Entry::Occupied(row) => row.into_mut(),
            Entry::Vacant(entry) => {
                let arcs = self
                    .topology
                    .neighbors(from)
                    .ok_or(LogisticsError::InvalidNetwork {
                        reason: "supply certificate position is outside the topology",
                    })?;
                let mut row = Vec::new();
                for (to, edge) in arcs {
                    if let Some(step) = self.policy.step(from, to, edge)? {
                        row.push((to, step));
                    }
                }
                entry.insert(row)
            }
        })
    }
}

type FrontierIndices = BTreeMap<HexId, Vec<usize>>;

fn invalid_certificate() -> LogisticsError {
    LogisticsError::InvalidSupplyCertificate
}

fn validate_seeds(
    topology: &CsrTopology,
    seeds: &[(HexId, SupplyLabel)],
) -> Result<(), LogisticsError> {
    if seeds.iter().any(|(hex, _)| !topology.contains(*hex)) {
        return Err(LogisticsError::InvalidInput);
    }
    Ok(())
}

fn push_candidate(
    frontier: &mut FrontierIndices,
    labels: &mut Vec<SupplyWitnessLabel>,
    candidate: SupplyWitnessLabel,
) -> Option<usize> {
    let entries = frontier.entry(candidate.hex).or_default();
    prune_for_candidate(entries, candidate.label, |&i| labels[i].label)?;
    let index = labels.len();
    labels.push(candidate);
    entries.push(index);
    Some(index)
}

fn find_cover(
    labels: &[SupplyWitnessLabel],
    frontier: &FrontierIndices,
    hex: HexId,
    candidate: SupplyLabel,
) -> Result<usize, LogisticsError> {
    frontier
        .get(&hex)
        .and_then(|entries| {
            entries
                .iter()
                .copied()
                .find(|&i| labels[i].label.dominates_for_field(candidate))
        })
        .ok_or(LogisticsError::InvalidNetwork {
            reason: "completed search has no dominating certificate label",
        })
}

/// Compact the provenance DAG to the ancestors of retained labels. Earlier
/// parent indices allow a single reverse marking pass and a forward remap.
fn compact(labels: &mut Vec<SupplyWitnessLabel>, frontier: &mut FrontierIndices) {
    let mut live = vec![false; labels.len()];
    for &i in frontier.values().flatten() {
        live[i] = true;
    }
    for (i, record) in labels.iter().enumerate().rev() {
        if live[i]
            && let SupplyWitnessOrigin::EarlierLabel(parent) = record.origin
        {
            live[parent] = true;
        }
    }
    let mut remap = vec![0; labels.len()];
    let mut old_index = 0;
    let mut new_index = 0;
    labels.retain_mut(|record| {
        let keep = live[old_index];
        if keep {
            if let SupplyWitnessOrigin::EarlierLabel(parent) = &mut record.origin {
                *parent = remap[*parent];
            }
            remap[old_index] = new_index;
            new_index += 1;
        }
        old_index += 1;
        keep
    });
    for i in frontier.values_mut().flatten() {
        *i = remap[*i];
    }
}

/// Produce a certificate using the same dominance and candidate budget as the
/// ordinary search. The budget is charged for every popped candidate.
pub fn search_supply_certificate(
    topology: &CsrTopology,
    seeds: &[(HexId, SupplyLabel)],
    policy: &dyn SupplyStepPolicy,
    max_candidates: usize,
) -> Result<SupplyCertificate, LogisticsError> {
    validate_seeds(topology, seeds)?;
    build_certificate(
        seeds,
        &mut ResolvedRows::new(topology, policy),
        max_candidates,
    )
}

fn build_certificate(
    seeds: &[(HexId, SupplyLabel)],
    rows: &mut ResolvedRows<'_>,
    max_candidates: usize,
) -> Result<SupplyCertificate, LogisticsError> {
    let mut pending: VecDeque<_> = seeds
        .iter()
        .enumerate()
        .map(|(index, &(hex, label))| SupplyWitnessLabel {
            hex,
            label,
            origin: SupplyWitnessOrigin::Seed(index),
        })
        .collect();
    let mut labels = Vec::new();
    let mut frontier = BTreeMap::new();
    let mut budget = max_candidates;
    while let Some(candidate) = pending.pop_front() {
        budget = budget
            .checked_sub(1)
            .ok_or(LogisticsError::SupplySearchBudgetExceeded)?;
        let Some(parent) = push_candidate(&mut frontier, &mut labels, candidate) else {
            continue;
        };
        if candidate.label.remaining.0 == 0 {
            continue;
        }
        for &(hex, step) in rows.at(candidate.hex)? {
            if let Some(label) = candidate.label.advance(step)? {
                pending.push_back(SupplyWitnessLabel {
                    hex,
                    label,
                    origin: SupplyWitnessOrigin::EarlierLabel(parent),
                });
            }
        }
    }

    compact(&mut labels, &mut frontier);
    let seed_covers = seeds
        .iter()
        .map(|&(hex, label)| find_cover(&labels, &frontier, hex, label))
        .collect::<Result<_, _>>()?;
    let mut edge_covers = Vec::new();
    for &i in frontier.values().flatten() {
        let record = labels[i];
        if record.label.remaining.0 == 0 {
            continue;
        }
        for &(to, step) in rows.at(record.hex)? {
            if let Some(next) = record.label.advance(step)? {
                edge_covers.push(find_cover(&labels, &frontier, to, next)?);
            }
        }
    }
    Ok(SupplyCertificate {
        labels,
        frontier: frontier.into_values().flatten().collect(),
        seed_covers,
        edge_covers,
    })
}

fn check_provenance(
    certificate: &SupplyCertificate,
    seeds: &[(HexId, SupplyLabel)],
    rows: &mut ResolvedRows<'_>,
) -> Result<(), LogisticsError> {
    for (i, record) in certificate.labels.iter().enumerate() {
        match record.origin {
            SupplyWitnessOrigin::Seed(index) => {
                if seeds.get(index) != Some(&(record.hex, record.label)) {
                    return Err(invalid_certificate());
                }
            }
            SupplyWitnessOrigin::EarlierLabel(index) => {
                let parent = certificate.labels[..i]
                    .get(index)
                    .ok_or_else(invalid_certificate)?;
                if parent.label.remaining.0 == 0 {
                    return Err(invalid_certificate());
                }
                let row = rows.at(parent.hex)?;
                let edge = row
                    .binary_search_by_key(&record.hex, |&(hex, _)| hex)
                    .map_err(|_| invalid_certificate())?;
                if !parent.label.check_path_step(row[edge].1, record.label)? {
                    return Err(invalid_certificate());
                }
            }
        }
    }
    Ok(())
}

fn check_cover(
    certificate: &SupplyCertificate,
    retained: &[bool],
    index: usize,
    hex: HexId,
    label: SupplyLabel,
) -> Result<(), LogisticsError> {
    let record = certificate
        .labels
        .get(index)
        .ok_or_else(invalid_certificate)?;
    if !retained[index] || record.hex != hex || !record.label.dominates_for_field(label) {
        return Err(invalid_certificate());
    }
    Ok(())
}

/// Check reachability and closure independently of the search. On success
/// return the exact ranked field for the supplied graph, seeds and policy.
/// Reach is maximized when disruption and distance tie, as in the nondominated
/// frontier; history and route length do not affect the field.
pub fn check_supply_certificate(
    topology: &CsrTopology,
    seeds: &[(HexId, SupplyLabel)],
    policy: &dyn SupplyStepPolicy,
    certificate: &SupplyCertificate,
) -> Result<BTreeMap<HexId, SupplyFieldValue>, LogisticsError> {
    validate_seeds(topology, seeds)?;
    check_certificate(seeds, certificate, &mut ResolvedRows::new(topology, policy))
}

fn check_certificate(
    seeds: &[(HexId, SupplyLabel)],
    certificate: &SupplyCertificate,
    rows: &mut ResolvedRows<'_>,
) -> Result<BTreeMap<HexId, SupplyFieldValue>, LogisticsError> {
    let mut retained = vec![false; certificate.labels.len()];
    for &i in &certificate.frontier {
        let marker = retained.get_mut(i).ok_or_else(invalid_certificate)?;
        if std::mem::replace(marker, true) {
            return Err(invalid_certificate());
        }
    }
    if certificate.seed_covers.len() != seeds.len() {
        return Err(invalid_certificate());
    }
    for (&(hex, label), &index) in seeds.iter().zip(&certificate.seed_covers) {
        check_cover(certificate, &retained, index, hex, label)?;
    }
    check_provenance(certificate, seeds, rows)?;
    let mut covers = certificate.edge_covers.iter().copied();
    let mut best = BTreeMap::<HexId, SupplyLabel>::new();
    for &i in &certificate.frontier {
        let record = certificate.labels[i];
        best.entry(record.hex)
            .and_modify(|current| {
                if record.label.prefers_certified_field(*current) {
                    *current = record.label;
                }
            })
            .or_insert(record.label);

        if record.label.remaining.0 == 0 {
            continue;
        }
        for &(hex, step) in rows.at(record.hex)? {
            if let Some(next) = record.label.advance(step)? {
                check_cover(
                    certificate,
                    &retained,
                    covers.next().ok_or_else(invalid_certificate)?,
                    hex,
                    next,
                )?;
            }
        }
    }
    if covers.next().is_some() {
        return Err(invalid_certificate());
    }

    best.into_iter()
        .map(|(hex, label)| {
            let reach =
                field_reach(label.remaining.0).ok_or(LogisticsError::SupplyLabelOverflow)?;
            Ok((
                hex,
                SupplyFieldValue {
                    reach: MovementPoints(reach),
                    disruption: label.disruption,
                },
            ))
        })
        .collect()
}

/// The checked field and the witness that can be independently rechecked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CertifiedSupplyField {
    pub field: BTreeMap<HexId, SupplyFieldValue>,
    pub certificate: SupplyCertificate,
}

/// Search and check in one operation while sharing the resolved edge cache.
/// A budget error never returns a partial certificate or field.
pub fn search_certified_supply_field(
    topology: &CsrTopology,
    seeds: &[(HexId, SupplyLabel)],
    policy: &dyn SupplyStepPolicy,
    max_candidates: usize,
) -> Result<CertifiedSupplyField, LogisticsError> {
    validate_seeds(topology, seeds)?;
    let mut rows = ResolvedRows::new(topology, policy);
    let certificate = build_certificate(seeds, &mut rows, max_candidates)?;
    let field = check_certificate(seeds, &certificate, &mut rows)?;
    Ok(CertifiedSupplyField { field, certificate })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::supply_label::SupplyMovementCost;
    use crate::supply_search::{DestinationSupplyPolicy, search_supply_field};
    use uoc_domain::HexEdge;

    fn directed_topology(rows: &[&[u32]]) -> CsrTopology {
        let mut offsets = vec![0];
        let mut arcs = Vec::new();
        for (from, targets) in rows.iter().enumerate() {
            for &to in *targets {
                arcs.push((
                    to as usize,
                    HexEdge::new(HexId(from as u32), HexId(to)).unwrap(),
                ));
            }
            offsets.push(arcs.len());
        }
        CsrTopology::from_parts((0..rows.len() as u32).map(HexId).collect(), offsets, arcs).unwrap()
    }

    struct Diamond {
        calls: Cell<usize>,
    }

    impl SupplyStepPolicy for Diamond {
        fn step(
            &self,
            from: HexId,
            to: HexId,
            _edge: HexEdge,
        ) -> Result<Option<SupplyStep>, LogisticsError> {
            self.calls.set(self.calls.get() + 1);
            let (movement, disruption) = match (from.0, to.0) {
                (0, 1) => (1, 6),
                (0, 2) => (2, 0),
                (3, 4) => (1, 100),
                _ => (1, 0),
            };
            Ok(Some(SupplyStep::new(
                SupplyMovementCost::points(movement),
                disruption,
            )))
        }
    }

    #[test]
    fn complete_field_matches_search_and_resolves_each_arc_once() {
        let graph = directed_topology(&[&[1, 2], &[3], &[3], &[4], &[], &[]]);
        let policy = Diamond {
            calls: Cell::new(0),
        };
        let seeds = [(HexId(0), SupplyLabel::start(5, 0))];

        let checked = search_certified_supply_field(&graph, &seeds, &policy, 32).unwrap();
        assert_eq!(policy.calls.get(), graph.arc_count());
        assert!(!checked.field.contains_key(&HexId(5)));

        policy.calls.set(0);
        assert_eq!(
            check_supply_certificate(&graph, &seeds, &policy, &checked.certificate),
            Ok(checked.field.clone()),
        );
        assert_eq!(policy.calls.get(), graph.arc_count());
        assert_eq!(
            search_supply_field(&graph, &seeds, &policy, 32),
            Ok(checked.field)
        );
        assert_eq!(
            search_certified_supply_field(&graph, &seeds, &policy, 1),
            Err(LogisticsError::SupplySearchBudgetExceeded),
        );
    }

    #[test]
    fn wide_frontier_does_not_multiply_cost_policy_calls() {
        let graph = directed_topology(&[&[1], &[]]);
        let seeds: Vec<_> = (1..=32)
            .map(|n| (HexId(0), SupplyLabel::start(n, n)))
            .collect();
        let policy = Diamond {
            calls: Cell::new(0),
        };
        let ordinary = search_supply_field(&graph, &seeds, &policy, 64).unwrap();
        assert_eq!(policy.calls.get(), 32);
        policy.calls.set(0);
        let checked = search_certified_supply_field(&graph, &seeds, &policy, 64).unwrap();
        assert_eq!(policy.calls.get(), 1);
        assert_eq!(checked.field, ordinary);
        assert_eq!(checked.certificate.edge_covers.len(), 32);
    }

    #[test]
    fn redundant_witnesses_keep_best_reach_at_equal_rank() {
        let graph = directed_topology(&[&[]]);
        let first = (HexId(0), SupplyLabel::start(1, 8));
        let second = (HexId(0), SupplyLabel::start(2, 8));
        let seeds = [first, second];
        let policy = DestinationSupplyPolicy::default();
        let certificate = SupplyCertificate {
            labels: seeds
                .iter()
                .enumerate()
                .map(|(index, &(hex, label))| SupplyWitnessLabel {
                    hex,
                    label,
                    origin: SupplyWitnessOrigin::Seed(index),
                })
                .collect(),
            frontier: vec![0, 1],
            seed_covers: vec![1, 1],
            edge_covers: vec![],
        };
        let field = check_supply_certificate(&graph, &seeds, &policy, &certificate).unwrap();
        assert_eq!(field[&HexId(0)].reach.0, 3);
    }

    #[test]
    fn rejects_missing_closure_and_fabricated_provenance() {
        let graph = directed_topology(&[&[1], &[2], &[]]);
        let seeds = [(HexId(0), SupplyLabel::start(3, 0))];
        let step = SupplyStep::new(SupplyMovementCost::points(1), 0);
        let policy = DestinationSupplyPolicy::new(BTreeMap::from([
            (HexId(1), Some(step)),
            (HexId(2), Some(step)),
        ]));
        let certificate = search_supply_certificate(&graph, &seeds, &policy, 8).unwrap();

        let mut missing = certificate.clone();
        missing.frontier.pop();
        missing.edge_covers.pop();
        assert_eq!(
            check_supply_certificate(&graph, &seeds, &policy, &missing),
            Err(LogisticsError::InvalidSupplyCertificate),
        );

        let mut cycle = certificate.clone();
        cycle.labels[1].origin = SupplyWitnessOrigin::EarlierLabel(1);
        assert_eq!(
            check_supply_certificate(&graph, &seeds, &policy, &cycle),
            Err(LogisticsError::InvalidSupplyCertificate),
        );

        let mut forged = certificate.clone();
        forged.labels[2].label.disruption.0 += 1;
        assert_eq!(
            check_supply_certificate(&graph, &seeds, &policy, &forged),
            Err(LogisticsError::InvalidSupplyCertificate),
        );

        let mut wrong_cover = certificate.clone();
        wrong_cover.edge_covers[1] = wrong_cover.frontier[0];
        assert_eq!(
            check_supply_certificate(&graph, &seeds, &policy, &wrong_cover),
            Err(LogisticsError::InvalidSupplyCertificate),
        );

        let changed_policy = DestinationSupplyPolicy::new(BTreeMap::from([
            (HexId(1), None),
            (HexId(2), Some(step)),
        ]));
        assert_eq!(
            check_supply_certificate(&graph, &seeds, &changed_policy, &certificate),
            Err(LogisticsError::InvalidSupplyCertificate),
        );
        assert_eq!(
            check_supply_certificate(&graph, &seeds, &policy, &SupplyCertificate::default()),
            Err(LogisticsError::InvalidSupplyCertificate),
        );
    }

    struct EarlyWorse;

    impl SupplyStepPolicy for EarlyWorse {
        fn step(
            &self,
            from: HexId,
            to: HexId,
            _edge: HexEdge,
        ) -> Result<Option<SupplyStep>, LogisticsError> {
            let disruption = match (from.0, to.0) {
                (0, 1) => 5,
                (3, 4) => 100,
                _ => 0,
            };
            Ok(Some(SupplyStep::new(
                SupplyMovementCost::points(1),
                disruption,
            )))
        }
    }

    #[test]
    fn compaction_preserves_dominated_ancestors_needed_by_live_witnesses() {
        let graph = directed_topology(&[&[1, 2], &[3], &[3], &[4], &[]]);
        let seeds = [(HexId(0), SupplyLabel::start(5, 0))];
        let checked = search_certified_supply_field(&graph, &seeds, &EarlyWorse, 32).unwrap();
        let certificate = &checked.certificate;
        let last = certificate
            .labels
            .iter()
            .find(|entry| entry.hex == HexId(4))
            .unwrap();
        let SupplyWitnessOrigin::EarlierLabel(parent) = last.origin else {
            panic!("the terminal field value must have a predecessor");
        };
        assert_eq!(certificate.labels[parent].hex, HexId(3));
        assert_eq!(certificate.labels[parent].label.disruption.0, 5);
        assert!(!certificate.frontier.contains(&parent));
        assert_eq!(checked.field[&HexId(3)].disruption.0, 0);
        assert_eq!(checked.field[&HexId(4)].disruption.0, 100);
    }

    #[test]
    fn accepts_terminal_roots_and_checks_faults_without_partial_fields() {
        let graph = directed_topology(&[&[1], &[]]);
        let terminal = [(HexId(0), SupplyLabel::start(0, 3))];
        let unknown = DestinationSupplyPolicy::default();
        let checked = search_certified_supply_field(&graph, &terminal, &unknown, 4).unwrap();
        assert_eq!(checked.field[&HexId(0)].reach.0, 1);
        assert!(!checked.field.contains_key(&HexId(1)));
        let unrestricted = [(HexId(0), SupplyLabel::start(1, 0))];
        assert!(matches!(
            search_certified_supply_field(&graph, &unrestricted, &unknown, 4),
            Err(LogisticsError::InvalidNetwork { .. }),
        ));

        let policy = DestinationSupplyPolicy::new(BTreeMap::from([(
            HexId(1),
            Some(SupplyStep::new(SupplyMovementCost::points(1), 0)),
        )]));
        let mut seed = SupplyLabel::start(1, 0);
        seed.distance = u32::MAX;
        assert_eq!(
            search_certified_supply_field(&graph, &[(HexId(0), seed)], &policy, 4),
            Err(LogisticsError::SupplyLabelOverflow),
        );
    }
}
