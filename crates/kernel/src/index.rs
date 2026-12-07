//! Row-major arithmetic shared by LegacyGrid and its Verus target.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A grid may use every u32 ID: it is the last index, not the count,
/// that must fit in HexId.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures ({
    let n = width as int * height as int;
    match r {
        Some(count) => count as int == n && 0 < n <= limit && n - 1 <= u32::MAX,
        None => !(0 < n <= limit && n - 1 <= u32::MAX),
    }
}),))]
pub fn cell_count(width: usize, height: usize, limit: usize) -> Option<usize> {
    let count = width.checked_mul(height)?;
    if count == 0 || count > limit || count - 1 > u32::MAX as usize {
        None
    } else {
        Some(count)
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    match r {
        Some(i) => i as int == u as int * height as int + v as int,
        None => u as int * height as int + v as int > usize::MAX as int,
    },
))]
pub fn encode(u: usize, v: usize, height: usize) -> Option<usize> {
    let row = match u.checked_mul(height) {
        Some(row) => row,
        None => return None,
    };
    row.checked_add(v)
}

#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    match result {
        Some((u, v)) => height > 0 && u as int == index as int / height as int
            && v as int == index as int % height as int,
        None => height == 0,
    },
))]
pub fn decode(index: usize, height: usize) -> Option<(usize, usize)> {
    if height == 0 {
        return None;
    }
    Some((index / height, index % height))
}
