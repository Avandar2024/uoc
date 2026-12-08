//! HQ control-area traversal, not HQ movement or supply-network disruption.
//! Caller enumerates owned, positionable neighbors and resolves current edge facts.
use crate::supply_cost::{Barrier, Bridge, Relief, TerrainMovement, Traffic, Weather};

/// Remaining command range after entering one adjacent hex. None is a *known*
/// blocked or over-budget edge, not a missing catalog, weather or bridge sample.
/// Evidence: router_hqs.pyc `_hq_cost.cost`, `_HQNode.make_a_move`;
/// `river_type_between_no_wadi` discards both wadis and ridges.
#[derive(Clone, Copy, Debug)]
pub struct HqAreaEdge {
    pub terrain: TerrainMovement,
    pub relief: Relief,
    pub traffic: Traffic,
    pub weather: Weather,
    pub barrier: Barrier,
    pub bridge: Bridge,
}
impl HqAreaEdge {
    pub fn remaining_after(self, remaining: u32) -> Option<u32> {
        let base = match self.terrain {
            TerrainMovement::Blocked => return None,
            TerrainMovement::Points(n) => remaining.checked_sub(n),
            TerrainMovement::ExhaustA => exhaust(remaining),
        };
        match self.barrier {
            Barrier::Escarpment if self.traffic == Traffic::None => return None,
            Barrier::MinorRiver if self.bridge == Bridge::None => return exhaust(remaining),
            Barrier::MajorRiver | Barrier::OtherRiver if self.bridge == Bridge::None => {
                return None;
            }
            _ => {}
        }
        let snowy_highlands = self.weather == Weather::Snow && self.relief != Relief::Other;
        let fast = match self.traffic {
            Traffic::Rail => !(self.weather == Weather::Snow && self.relief == Relief::Alpine),
            Traffic::Road => !snowy_highlands,
            Traffic::DirtRoad => self.weather != Weather::Mud && !snowy_highlands,
            Traffic::None => false,
        };
        if fast { remaining.checked_sub(1) } else { base }
    }
}
fn exhaust(remaining: u32) -> Option<u32> {
    (remaining >= 3).then_some(0)
} // decompiled_constants.py:supply_cost_A

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: HqAreaEdge = HqAreaEdge {
        terrain: TerrainMovement::Points(2),
        relief: Relief::Mountain,
        traffic: Traffic::Rail,
        weather: Weather::Snow,
        barrier: Barrier::None,
        bridge: Bridge::None,
    };
    #[test]
    fn crossings_precede_traffic_and_a_spends_the_whole_budget() {
        for (edge, budget, want) in [
            (
                HqAreaEdge {
                    terrain: TerrainMovement::Blocked,
                    ..BASE
                },
                9,
                None,
            ),
            (
                HqAreaEdge {
                    barrier: Barrier::MinorRiver,
                    ..BASE
                },
                2,
                None,
            ),
            (
                HqAreaEdge {
                    barrier: Barrier::MinorRiver,
                    ..BASE
                },
                7,
                Some(0),
            ),
            (
                HqAreaEdge {
                    barrier: Barrier::MajorRiver,
                    ..BASE
                },
                7,
                None,
            ),
            (
                HqAreaEdge {
                    barrier: Barrier::MajorRiver,
                    bridge: Bridge::Pontoon,
                    ..BASE
                },
                2,
                Some(1),
            ),
            (
                HqAreaEdge {
                    barrier: Barrier::Escarpment,
                    traffic: Traffic::None,
                    ..BASE
                },
                7,
                None,
            ),
            (
                HqAreaEdge {
                    barrier: Barrier::Escarpment,
                    ..BASE
                },
                2,
                Some(1),
            ),
            (
                HqAreaEdge {
                    barrier: Barrier::Ridge,
                    traffic: Traffic::None,
                    ..BASE
                },
                2,
                Some(0),
            ),
            (
                HqAreaEdge {
                    terrain: TerrainMovement::ExhaustA,
                    ..BASE
                },
                4,
                Some(3),
            ),
            (
                HqAreaEdge {
                    terrain: TerrainMovement::ExhaustA,
                    traffic: Traffic::None,
                    ..BASE
                },
                4,
                Some(0),
            ),
        ] {
            assert_eq!(edge.remaining_after(budget), want, "{edge:?}");
        }
    }
    #[test]
    fn traffic_uses_destination_weather_and_relief() {
        for (traffic, relief, weather, want) in [
            (Traffic::Rail, Relief::Alpine, Weather::Snow, None),
            (Traffic::Rail, Relief::Mountain, Weather::Snow, Some(0)),
            (Traffic::Road, Relief::Mountain, Weather::Snow, None),
            (Traffic::Road, Relief::Other, Weather::Snow, Some(0)),
            (Traffic::DirtRoad, Relief::Other, Weather::Mud, None),
            (Traffic::DirtRoad, Relief::Alpine, Weather::Dry, Some(0)),
        ] {
            assert_eq!(
                (HqAreaEdge {
                    traffic,
                    relief,
                    weather,
                    ..BASE
                })
                .remaining_after(1),
                want
            );
        }
    }
}
