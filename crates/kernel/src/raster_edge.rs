//! Source UVT edge indexing with explicit raster bounds.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn edge_key(u: int, v: int, side: usize) -> (int, int, usize) {
        let parity = u % 2;
        match side {
            0 => (u - 1, v + parity - 1, 0),
            1 => (u, v, 2),
            2 => (u, v, 1),
            3 => (u - 1, v + parity, 0),
            4 => (u - 1, v + parity, 2),
            _ => (u - 1, v + parity - 1, 1),
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(key => ensures ({
    let (x, y, t) = edge_key(u as int, v as int, side);
    match key {
        Some((a, b, slot)) => side < 6 && a as int == x && b as int == y && slot == t
            && a < width && b < height,
        None => side >= 6 || !(0 <= x < width && 0 <= y < height),
    }
}),))]
pub fn encode(
    u: usize,
    v: usize,
    width: usize,
    height: usize,
    side: usize,
) -> Option<(usize, usize, usize)> {
    if side >= 6 {
        return None;
    }
    let offsets = if u % 2 == 0 {
        [
            (-1, -1, 0),
            (0, 0, 2),
            (0, 0, 1),
            (-1, 0, 0),
            (-1, 0, 2),
            (-1, -1, 1),
        ]
    } else {
        [
            (-1, 0, 0),
            (0, 0, 2),
            (0, 0, 1),
            (-1, 1, 0),
            (-1, 1, 2),
            (-1, 0, 1),
        ]
    };
    let (du, dv, t) = offsets[side];
    let x = u.checked_add_signed(du)?;
    let y = v.checked_add_signed(dv)?;
    if x < width && y < height {
        Some((x, y, t))
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(pair => ensures ({
    let origin = (u as int, v as int);
    let up = super::neighbor::target(origin.0, origin.1, 1);
    let down = super::neighbor::target(origin.0, origin.1, 2);
    let (first, second) = match t {
        0 => (up, down),
        1 => (origin, down),
        _ => (origin, up),
    };
    match pair {
        Some(((x, y), (a, b))) => u < width && v < height && t < 3
            && (x as int, y as int) == first
            && (a as int, b as int) == second
            && x < width && y < height && a < width && b < height,
        None => u >= width || v >= height || t >= 3 || !(0 <= first.0 < width && 0 <= first.1 < height
            && 0 <= second.0 < width && 0 <= second.1 < height),
    }
}),))]
pub fn decode(
    u: usize,
    v: usize,
    width: usize,
    height: usize,
    t: usize,
) -> Option<((usize, usize), (usize, usize))> {
    use super::neighbor::step;

    if u >= width || v >= height {
        return None;
    }
    match t {
        0 => Some((step(u, v, width, height, 1)?, step(u, v, width, height, 2)?)),
        1 => Some(((u, v), step(u, v, width, height, 2)?)),
        2 => Some(((u, v), step(u, v, width, height, 1)?)),
        _ => None,
    }
}
