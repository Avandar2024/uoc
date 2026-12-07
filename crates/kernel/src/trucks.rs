//! Count arithmetic for delayed truck inventory.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    match result {
        Some(total) => total as int == current as int + added as int,
        None => current as int + added as int > u32::MAX,
    },
))]
pub fn add_counts(current: u32, added: u32) -> Option<u32> {
    current.checked_add(added)
}

/// Return the remaining and removed counts in that order.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    result.1 == if requested <= current { requested } else { current },
    result.0 as int + result.1 as int == current as int,
))]
pub fn remove_count(current: u32, requested: u32) -> (u32, u32) {
    let removed = if requested <= current {
        requested
    } else {
        current
    };
    (current - removed, removed)
}
