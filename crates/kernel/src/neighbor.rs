//! One source-ordered step on the odd-column UV grid.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
const OFFSETS: [[(isize, isize); 6]; 2] = [
    [(0, -1), (1, -1), (1, 0), (0, 1), (-1, 0), (-1, -1)],
    [(0, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0)],
];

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

    pub open spec fn matches_target(
        actual: Option<(usize, usize)>,
        expected: (int, int),
        width: usize,
        height: usize,
    ) -> bool {
        let (x, y) = expected;
        match actual {
            Some((a, b)) => a as int == x && b as int == y && a < width && b < height,
            None => !(0 <= x < width && 0 <= y < height),
        }
    }

    pub open spec fn matches_id(
        actual: Option<u32>,
        expected: (int, int),
        width: usize,
        height: usize,
    ) -> bool {
        let (u, v) = expected;
        let id = u * height as int + v;
        let representable = 0 <= u < width && 0 <= v < height && id <= u32::MAX;
        match actual {
            Some(value) => representable && value as int == id,
            None => !representable,
        }
    }

}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    if side < 6 {
        matches_target(r, target(u as int, v as int, side), width, height)
    } else {
        r == None
    },
))]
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
    let (du, dv) = OFFSETS[u % 2][side];
    let x = u.checked_add_signed(du)?;
    let y = v.checked_add_signed(dv)?;
    if x < width && y < height {
        Some((x, y))
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures ({
    match (base, row) {
        (Some(base), Some(row)) => {
            let id = base as int + row as int;
            match result {
                Some(value) => value as int == id,
                None => id > u32::MAX,
            }
        },
        _ => result == None,
    }
}),))]
fn id_at(base: Option<usize>, row: Option<usize>) -> Option<u32> {
    let id = base?.checked_add(row?)?;
    if id <= u32::MAX as usize {
        Some(id as u32)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    match result {
        Some(base) => base as int == column as int * height as int,
        None => column as int * height as int > usize::MAX,
    },
))]
fn column_start(column: usize, height: usize) -> Option<usize> {
    column.checked_mul(height)
}

/// Compute all six source-ordered neighbor IDs, sharing column starts and row bounds.
/// An origin outside the rectangle has no neighbors.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    forall |side: int| 0 <= side < 6 ==> (
        if u < width && v < height {
            matches_id(
                #[trigger] result@[side], target(u as int, v as int, side as usize), width, height,
            )
        } else {
            result@[side] == None
        }
    ),
))]
pub fn all_ids(u: usize, v: usize, width: usize, height: usize) -> [Option<u32>; 6] {
    if u >= width || v >= height {
        return [None; 6];
    }

    let center = column_start(u, height);
    let left = if u > 0 {
        column_start(u - 1, height)
    } else {
        None
    };
    let right = if u + 1 < width {
        column_start(u + 1, height)
    } else {
        None
    };
    let below = v.checked_sub(1);
    let above = if v + 1 < height { Some(v + 1) } else { None };
    let (lower, upper) = if u % 2 == 0 {
        (below, Some(v))
    } else {
        (Some(v), above)
    };
    [
        id_at(center, below),
        id_at(right, lower),
        id_at(right, upper),
        id_at(center, above),
        id_at(left, upper),
        id_at(left, lower),
    ]
}

/// Find the source-ordered side between two coordinates.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(side => ensures
    match side { Some(s) => s < 6, None => true },
    forall |s: usize| s < 6 ==> (
        (side == Some(s)) <==> (#[trigger] target(u as int, v as int, s) == (x as int, y as int))
    ),
))]
pub fn direction(u: usize, v: usize, x: usize, y: usize) -> Option<usize> {
    let below = v > y && v - y == 1;
    let above = y > v && y - v == 1;
    if u == x {
        return if below {
            Some(0)
        } else if above {
            Some(3)
        } else {
            None
        };
    }

    let (lower_side, upper_side) = if x > u && x - u == 1 {
        (1, 2)
    } else if u > x && u - x == 1 {
        (5, 4)
    } else {
        return None;
    };
    let same_row = v == y;
    let odd_column = u % 2 != 0;
    let (lower, upper) = if odd_column {
        (same_row, above)
    } else {
        (below, same_row)
    };
    if lower {
        Some(lower_side)
    } else if upper {
        Some(upper_side)
    } else {
        None
    }
}
