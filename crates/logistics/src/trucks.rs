//! Available trucks by delay; this is data manipulation, not supply routing.
//!
//! Source: `state/gamelike/decompiled_gamelike.py:588-605,612-633`.
//! Callers must determine delay from verified context; this type does not infer
//! whether a hub is supplied and does not own live simulation state.

use crate::LogisticsError;
use uoc_kernel::trucks::{add_counts, remove_count};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TruckQueue {
    slots: Vec<u32>,
}

impl TruckQueue {
    pub fn from_slots(slots: Vec<u32>) -> Self {
        Self { slots }
    }

    pub fn slots(&self) -> &[u32] {
        &self.slots
    }

    /// Missing delays contain zero, without extending the queue.
    pub fn available(&self, delay: usize) -> u32 {
        self.slots.get(delay).copied().unwrap_or(0)
    }

    /// Extend with zero slots and add at the requested delay atomically.
    pub fn add(&mut self, delay: usize, count: u32) -> Result<(), LogisticsError> {
        let new_count =
            add_counts(self.available(delay), count).ok_or(LogisticsError::TruckQueueOverflow)?;
        let needed = delay
            .checked_add(1)
            .ok_or(LogisticsError::TruckQueueOverflow)?;
        if needed > self.slots.len() {
            self.slots
                .try_reserve(needed - self.slots.len())
                .map_err(|_| LogisticsError::TruckQueueOverflow)?;
            self.slots.resize(needed, 0);
        }
        self.slots[delay] = new_count;
        Ok(())
    }

    /// Source removal is capped by availability; returns the amount removed.
    pub fn remove(&mut self, delay: usize, count: u32) -> u32 {
        match self.slots.get_mut(delay) {
            Some(slot) => {
                let (remaining, removed) = remove_count(*slot, count);
                *slot = remaining;
                removed
            }
            None => 0,
        }
    }

    /// Fold the current slot into the next and shift, preserving a single slot.
    pub fn advance(&mut self) -> Result<(), LogisticsError> {
        if self.slots.len() > 1 {
            let next = add_counts(self.slots[0], self.slots[1])
                .ok_or(LogisticsError::TruckQueueOverflow)?;
            self.slots.remove(0);
            self.slots[0] = next;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_preserves_delays_and_rolls_forward() {
        let mut queue = TruckQueue::from_slots(vec![2]);
        assert_eq!(queue.available(3), 0);
        queue.add(3, 4).unwrap();
        assert_eq!(queue.slots(), &[2, 0, 0, 4]);
        assert_eq!(queue.remove(0, 5), 2);
        assert_eq!(queue.remove(8, 5), 0);
        queue.add(0, 3).unwrap();
        queue.advance().unwrap();
        assert_eq!(queue.slots(), &[3, 0, 4]);
        queue.advance().unwrap();
        queue.advance().unwrap();
        assert_eq!(queue.slots(), &[7]);
        queue.advance().unwrap();
        assert_eq!(queue.slots(), &[7]);
    }

    #[test]
    fn overflow_leaves_queue_unchanged() {
        let mut queue = TruckQueue::from_slots(vec![u32::MAX, 1]);
        let original = queue.clone();
        assert_eq!(queue.add(0, 1), Err(LogisticsError::TruckQueueOverflow));
        assert_eq!(queue, original);
        assert_eq!(queue.advance(), Err(LogisticsError::TruckQueueOverflow));
        assert_eq!(queue, original);
        assert_eq!(
            queue.add(usize::MAX, 1),
            Err(LogisticsError::TruckQueueOverflow)
        );
        assert_eq!(queue, original);
    }
}
