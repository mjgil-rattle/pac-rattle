//! Verus contracts for the split-conformal quantile index.
//!
//! `ConformalCalibrator::compute_quantile` computes
//! `min(ceil((n + 1)(1 - alpha)), n) - 1` in `f64`. Verus has no rounding
//! model for floats, so the contract is stated over the same arithmetic in
//! integers: `alpha = num / den` with `0 <= num < den`, and
//! `ceil((n + 1)(1 - alpha)) = ceil((n + 1)(den - num) / den)`.
//!
//! The float code agrees with this model whenever `(n + 1)(1 - alpha)` is
//! exactly representable and its `ceil` is exact — true for the calibration
//! sets this crate uses. The theorem proved here is the one the design
//! document asked for: the index is inside `[0, n - 1]` and non-increasing
//! in alpha.
//!
//! ```text
//! verus verus/conformal_contracts.rs
//! ```

use vstd::prelude::*;

verus! {

/// `ceil(a / b)` for `b > 0`, in integers.
pub open spec fn ceil_div(a: int, b: int) -> int
    recommends b > 0,
{
    (a + (b - 1)) / b
}

/// The quantile index for `alpha = num / den`: `min(ceil((n+1)(1-alpha)), n) - 1`.
pub open spec fn conformal_index(n: int, num: int, den: int) -> int
    recommends n >= 1 && den >= 1 && num < den,
{
    let index_f = ceil_div((n + 1) * (den - num), den);
    if index_f < n { index_f - 1 } else { n - 1 }
}

// --- The arithmetic lemmas the proofs below need -------------------------

/// A product of two positive integers is at least one.
proof fn product_at_least_one(a: int, b: int)
    requires a >= 1, b >= 1,
    ensures a * b >= 1,
{
    assert(a * b >= 1) by (nonlinear_arith)
        requires a >= 1, b >= 1,
    ;
}

/// `ceil(a / den) >= 1` for `a >= 1` and `den >= 1`.
proof fn ceil_div_at_least_one(a: int, den: int)
    requires a >= 1, den >= 1,
    ensures ceil_div(a, den) >= 1,
{
    assert((a + den - 1) / den >= 1) by (nonlinear_arith)
        requires a >= 1, den >= 1,
    ;
}

/// `ceil` is monotone.
proof fn ceil_div_is_monotone(a: int, b: int, den: int)
    requires a >= b, den >= 1,
    ensures ceil_div(a, den) >= ceil_div(b, den),
{
    assert((a + den - 1) / den >= (b + den - 1) / den) by (nonlinear_arith)
        requires a >= b, den >= 1,
    ;
}

/// `ceil(k * den / den) == k`.
proof fn ceil_div_exact_multiple(k: int, den: int)
    requires den >= 1,
    ensures ceil_div(k * den, den) == k,
{
    assert((k * den + den - 1) / den == k) by (nonlinear_arith)
        requires den >= 1,
    ;
}

// --- The theorems ---------------------------------------------------------

/// The index is always a valid index into a calibration set of size `n`.
proof fn index_within_bounds(n: int, num: int, den: int)
    requires n >= 1, den >= 1, num < den,
    ensures conformal_index(n, num, den) < n,
{
    let a = (n + 1) * (den - num);
    assert(den - num >= 1);
    product_at_least_one(n + 1, den - num);
    let index_f = ceil_div(a, den);
    ceil_div_at_least_one(a, den);
    if index_f < n {
        assert(index_f - 1 < n);
    } else {
        assert(n - 1 < n);
    }
}

/// Raising alpha (asking for less coverage) lowers or keeps the index:
/// `num1 <= num2` implies `index(num1) >= index(num2)`.
proof fn index_is_non_increasing_in_alpha(n: int, num1: int, num2: int, den: int)
    requires n >= 1, den >= 1, num1 <= num2, num2 < den,
    ensures conformal_index(n, num1, den) >= conformal_index(n, num2, den),
{
    assert(den - num1 >= den - num2);
    assert(n + 1 > 0);
    assert((n + 1) * (den - num1) >= (n + 1) * (den - num2)) by (nonlinear_arith)
        requires den - num1 >= den - num2, n + 1 > 0,
    ;
    ceil_div_is_monotone((n + 1) * (den - num1), (n + 1) * (den - num2), den);
    if ceil_div((n + 1) * (den - num1), den) < n
        && ceil_div((n + 1) * (den - num2), den) < n
    {
        assert(ceil_div((n + 1) * (den - num1), den) - 1 >= ceil_div((n + 1) * (den - num2), den) - 1);
    } else if ceil_div((n + 1) * (den - num1), den) >= n
        && ceil_div((n + 1) * (den - num2), den) < n
    {
        assert(n - 1 >= ceil_div((n + 1) * (den - num2), den) - 1);
    } else if ceil_div((n + 1) * (den - num1), den) >= n
        && ceil_div((n + 1) * (den - num2), den) >= n
    {
        assert(n - 1 >= n - 1);
    }
}

/// At `alpha = 0` the interval must cover the whole calibration set, so the
/// index is the largest one.
proof fn index_is_maximum_at_zero_alpha(n: int, den: int)
    requires n >= 1, den >= 1,
    ensures conformal_index(n, 0, den) == n - 1,
{
    ceil_div_exact_multiple(n + 1, den);
    assert(ceil_div((n + 1) * den, den) == n + 1);
    assert(n + 1 >= n);
}

// --- The executable integer model ----------------------------------------

/// The executable integer model, with the same shape as the `f64` code.
pub fn conformal_index_exec(n: usize, num: usize, den: usize) -> (index: usize)
    requires
        n >= 1,
        den >= 1,
        num < den,
        ((n as int) + 2) * (den as int) <= usize::MAX as int,
    ensures
        index == conformal_index(n as int, num as int, den as int),
        index < n,
{
    proof {
        let nin: int = n as int;
        let nun: int = num as int;
        let d: int = den as int;
        assert(0 < d - nun && d - nun <= d);
        assert(nin + 1 <= nin + 2);
        assert(nin + 2 <= (nin + 2) * d) by (nonlinear_arith)
            requires nin + 2 >= 0, d >= 1,
        ;
        assert(nin + 2 <= usize::MAX as int);
        assert(nin + 1 < usize::MAX as int);
        assert((nin + 1) * (d - nun) <= (nin + 1) * d) by (nonlinear_arith)
            requires nin + 1 >= 0, 0 <= d - nun, d - nun <= d,
        ;
        assert((nin + 1) * d <= (nin + 2) * d) by (nonlinear_arith)
            requires nin + 1 <= nin + 2, d >= 0,
        ;
        assert((nin + 1) * (d - nun) <= (nin + 2) * d);
        assert((nin + 1) * (d - nun) + (d - 1) < (nin + 2) * d) by (nonlinear_arith)
            requires (nin + 1) * (d - nun) <= (nin + 1) * d, d >= 1,
        ;
    }
    let numerator = (n + 1) * (den - num);
    let index_f = (numerator + (den - 1)) / den;
    proof {
        assert((den as int) - (num as int) >= 1);
        product_at_least_one((n as int) + 1, (den as int) - (num as int));
        assert(numerator as int == ((n as int) + 1) * ((den as int) - (num as int)));
        assert(numerator as int >= 1);
        assert(index_f as int == ceil_div(numerator as int, den as int));
        ceil_div_at_least_one(numerator as int, den as int);
        assert(index_f >= 1);
    }
    if index_f < n {
        proof {
            index_within_bounds(n as int, num as int, den as int);
        }
        index_f - 1
    } else {
        n - 1
    }
}

fn main() {}

}
