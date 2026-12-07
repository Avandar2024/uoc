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

/// Decode two indices when their columns differ by at most one, using one division.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    match result {
        Some(((u, v), (x, y))) => height > 0
            && u as int == from as int / height as int && v as int == from as int % height as int
            && x as int == to as int / height as int && y as int == to as int % height as int
            && u <= x as int + 1 && x <= u as int + 1,
        None => height == 0 || ({
            let u = from as int / height as int;
            let x = to as int / height as int;
            x + 1 < u || u + 1 < x
        }),
    },
))]
pub fn decode_neighbor_columns(
    from: usize,
    to: usize,
    height: usize,
) -> Option<((usize, usize), (usize, usize))> {
    if height == 0 {
        return None;
    }
    let u = from / height;
    let v = from % height;
    #[cfg(verus_keep_ghost)]
    proof! {
        use vstd::arithmetic::div_mod::lemma_fundamental_div_mod;
        lemma_fundamental_div_mod(from as int, height as int);
        lemma_fundamental_div_mod(to as int, height as int);
        assert(height as int * u as int == u as int * height as int) by(nonlinear_arith);
        let q = to as int / height as int;
        assert(height as int * q == q * height as int) by(nonlinear_arith);
        assert(from as int == u as int * height as int + v as int);
        assert(v <= from);
    }
    let base = from - v;
    let (x, y) = if to >= base {
        let offset = to - base;
        if offset < height {
            (u, offset)
        } else {
            let row = offset - height;
            if row >= height {
                #[cfg(verus_keep_ghost)]
                proof! {
                    let h = height as int;
                    let q = to as int / h;
                    let r = to as int % h;
                    assert(u as int + 1 < q) by(nonlinear_arith)
                        requires h > 0, 0 <= r < h,
                            to as int == q * h + r, to as int >= u as int * h + 2 * h;
                }
                return None;
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(u <= base) by(nonlinear_arith)
                    requires u >= 0, height >= 1, base as int == u as int * height as int;
            }
            (u + 1, row)
        }
    } else {
        let gap = base - to;
        if gap > height {
            #[cfg(verus_keep_ghost)]
            proof! {
                let h = height as int;
                let q = to as int / h;
                let r = to as int % h;
                assert(q + 1 < u as int) by(nonlinear_arith)
                    requires h > 0, r >= 0,
                        to as int == q * h + r, (to as int) < u as int * h - h;
            }
            return None;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(u > 0) by(nonlinear_arith)
                requires base > to, base as int == u as int * height as int;
        }
        (u - 1, height - gap)
    };

    #[cfg(verus_keep_ghost)]
    proof! {
        use vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse;
        assert(to as int == x as int * height as int + y as int) by(nonlinear_arith)
            requires to as int == u as int * height as int + (to as int - base as int),
                (x == u && y as int == to as int - base as int)
                || (x as int == u as int + 1 && y as int == to as int - base as int - height as int)
                || (x as int == u as int - 1 && y as int == to as int - base as int + height as int);
        lemma_fundamental_div_mod_converse(to as int, height as int, x as int, y as int);
    }
    Some(((u, v), (x, y)))
}
