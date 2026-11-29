//! Model of the unordered edge contract in crates/domain/src/ids.rs.
//! This is a separate model, not a verification of the production function.
use vstd::prelude::*;

verus! {

spec fn low(a: u32, b: u32) -> u32 {
    if a <= b { a } else { b }
}

spec fn high(a: u32, b: u32) -> u32 {
    if a <= b { b } else { a }
}

proof fn unordered_edge_properties(a: u32, b: u32)
    ensures
        low(a, b) == low(b, a),
        high(a, b) == high(b, a),
        low(a, b) <= high(a, b),
        (a != b) ==> low(a, b) < high(a, b),
        (low(a, b) == a && high(a, b) == b)
            || (low(a, b) == b && high(a, b) == a),
{
}

fn main() {}

}
