//! Shared counter representations. Callers own rejection policy and gameplay effects.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupplyLevel {
    Empty = 0,
    Low = 1,
    Partial = 2,
    Full = 3,
}

impl SupplyLevel {
    pub const fn get(self) -> u8 {
        self as u8
    }

    /// Accept decoded unsigned inputs and signed battle counters without truncation.
    pub fn checked(raw: impl Into<i32>) -> Option<Self> {
        match raw.into() {
            0 => Some(Self::Empty),
            1 => Some(Self::Low),
            2 => Some(Self::Partial),
            3 => Some(Self::Full),
            _ => None,
        }
    }
}

/// Active and suppressed levels occupy the same HQ branch capacity.
pub const MAX_HQ_BRANCH_LEVEL: u8 = 3;

pub fn full_branch_level(active: u8, suppressed: u8) -> Option<u8> {
    active
        .checked_add(suppressed)
        .filter(|&n| n <= MAX_HQ_BRANCH_LEVEL)
}

/// Highest representable entrenchment, not an order eligibility check.
pub const MAX_ENTRENCHMENT: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnitExperience(u16);

impl UnitExperience {
    pub const MAX: u16 = 399;

    pub fn checked(raw: impl Into<i32>) -> Option<Self> {
        let value = u16::try_from(raw.into()).ok()?;
        (value <= Self::MAX).then_some(Self(value))
    }

    pub fn get(self) -> u16 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suppression_counts_toward_the_branch_limit_without_wrapping() {
        assert_eq!(full_branch_level(0, 0), Some(0));
        assert_eq!(full_branch_level(0, 3), Some(3));
        assert_eq!(full_branch_level(2, 1), Some(3));
        assert_eq!(full_branch_level(3, 1), None);
        assert_eq!(full_branch_level(255, 1), None);
    }

    #[test]
    fn signed_and_unsigned_inputs_have_the_same_domain() {
        for (raw, expected) in [
            (0u8, SupplyLevel::Empty),
            (1, SupplyLevel::Low),
            (2, SupplyLevel::Partial),
            (3, SupplyLevel::Full),
        ] {
            assert_eq!(expected.get(), raw);
            assert_eq!(SupplyLevel::checked(raw), Some(expected));
            assert_eq!(SupplyLevel::checked(i32::from(raw)), Some(expected));
        }
        for raw in [0u16, 99, 100, 399] {
            let value = UnitExperience::checked(raw).unwrap();
            assert_eq!(value.get(), raw);
            assert_eq!(UnitExperience::checked(i32::from(raw)), Some(value));
        }
        for raw in [i32::MIN, -1, 4, 256, i32::MAX] {
            assert_eq!(SupplyLevel::checked(raw), None);
        }
        for raw in [i32::MIN, -1, 400, 65536, i32::MAX] {
            assert_eq!(UnitExperience::checked(raw), None);
        }
    }
}
