#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    match result {
        None => a == b,
        Some((lo, hi)) => lo < hi && ((lo == a && hi == b) || (lo == b && hi == a)),
    },
))]
pub fn ordered(a: u32, b: u32) -> Option<(u32, u32)> {
    if a < b {
        Some((a, b))
    } else if b < a {
        Some((b, a))
    } else {
        None
    }
}
