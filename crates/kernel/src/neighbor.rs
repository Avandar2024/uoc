//! One source-ordered step on the odd-column UV grid.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn target(u: int, v: int, side: usize) -> (int, int) {
        let p = u % 2;
        match side {
            0 => (u, v - 1),
            1 => (u + 1, v + p - 1),
            2 => (u + 1, v + p),
            3 => (u, v + 1),
            4 => (u - 1, v + p),
            _ => (u - 1, v + p - 1),
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures ({
    let (x, y) = target(u as int, v as int, side);
    match r {
        Some((a, b)) => side < 6 && a as int == x && b as int == y && a < width && b < height,
        None => side >= 6 || !(0 <= x < width && 0 <= y < height),
    }
}),))]
pub fn step(
    u: usize,
    v: usize,
    width: usize,
    height: usize,
    side: usize,
) -> Option<(usize, usize)> {
    if side >= 6 {
        return None;
    }
    let offsets = if u % 2 == 0 {
        [(0, -1), (1, -1), (1, 0), (0, 1), (-1, 0), (-1, -1)]
    } else {
        [(0, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0)]
    };
    let (du, dv) = offsets[side];
    let x = u.checked_add_signed(du)?;
    let y = v.checked_add_signed(dv)?;
    if x < width && y < height {
        Some((x, y))
    } else {
        None
    }
}
