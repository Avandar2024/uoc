//! Compiled balance parameters. No scenario, action or save can override these.

#[derive(Clone, Copy)]
pub(crate) struct TruckRules {
    pub capacity: u8,
    pub initial_value: u16,
    pub supplied_delay: u8,
    pub isolated_delay: u8,
}

// decompiled_constants.py:22 (max_supply_hubs). The scenario schema also
// limits initial hubs to five trucks. Deployment refunds are always immediate.
pub(crate) const TRUCKS: TruckRules = TruckRules {
    capacity: 5,
    initial_value: 100,
    supplied_delay: 1,
    isolated_delay: 2,
};

// All initial hubs must fit, and every allocatable size needs a routing slot.
const _: () = assert!(TRUCKS.capacity == uoc_scenario::InitialSupplyHub::MAX_TRUCKS);

impl TruckRules {
    fn identity(self) -> [u8; 6] {
        let [lo, hi] = self.initial_value.to_le_bytes();
        [
            1,
            self.capacity,
            lo,
            hi,
            self.supplied_delay,
            self.isolated_delay,
        ]
    }
}

/// Versioned bytes for the trusted host's ruleset digest. The first byte
/// identifies the layout. Algorithm and host identity are separate inputs.
pub fn balance_identity() -> [u8; 6] {
    TRUCKS.identity()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_hub_value_is_routable() {
        let value = i32::from(TRUCKS.initial_value);
        assert!(uoc_logistics::supply_network::SupplyDeficit::from_value(value).is_some());
    }

    #[test]
    fn identity_pins_defaults_and_distinguishes_each_parameter() {
        assert_eq!(balance_identity(), [1, 5, 100, 0, 1, 2]);
        for rules in [
            TruckRules {
                capacity: 4,
                ..TRUCKS
            },
            TruckRules {
                initial_value: 356,
                ..TRUCKS
            },
            TruckRules {
                supplied_delay: 2,
                ..TRUCKS
            },
            TruckRules {
                isolated_delay: 3,
                ..TRUCKS
            },
        ] {
            assert_ne!(rules.identity(), balance_identity());
        }
    }
}
