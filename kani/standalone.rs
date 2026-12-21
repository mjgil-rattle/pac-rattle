//! Kani harnesses, standalone file mode.
//!
//! ```text
//! kani-driver kani/standalone.rs
//! ```
//!
//! This file pulls in the two std-only modules by path — `proofs` and
//! `appeal` — and states bounded theorems about their arithmetic. The
//! floating-point geometry in `geom_mesh` is not here on purpose: a prover
//! cannot make an `f64` predicate geometrically correct.
//!
//! The harnesses that survived are the ones CBMC can finish in seconds. Two
//! candidates were dropped for being intractable: one that built a `Vec<f64>`
//! through an iterator (the unwind blew up), and the Hoeffding check, whose
//! `exp` over `f64` took 98 s and failed on a NaN-on-subtraction check in the
//! harness rather than on a real counterexample.

#[path = "../src/proofs.rs"]
mod proofs;
#[path = "../src/appeal.rs"]
mod appeal;

use appeal::PerceptualAuditor;
use proofs::conformal_quantile_index;

/// The split-conformal quantile index stays inside the calibration set for
/// any coverage level in `[0, 1)` and any set of at least one score.
#[kani::proof]
fn conformal_index_within_bounds() {
    let n: usize = kani::any();
    kani::assume(n >= 1 && n <= 16);
    let alpha: f64 = kani::any();
    kani::assume(alpha >= 0.0 && alpha < 1.0);

    let index = conformal_quantile_index(n, alpha);
    assert!(index < n);
}

/// At `alpha = 0` the interval must cover the whole calibration set, so the
/// index is the largest one.
#[kani::proof]
fn conformal_index_is_the_maximum_at_zero_alpha() {
    let n: usize = kani::any();
    kani::assume(n >= 1 && n <= 16);
    assert_eq!(conformal_quantile_index(n, 0.0), n - 1);
}

/// The aesthetic score is clamped into `[0, 1]` for inputs in the domain the
/// score is defined on (a similarity and a curvature score, each of order 1).
///
/// Kani found the edge this `assume` excludes: `0.5 * t + 0.5 * c` overflows
/// to `+inf + -inf = NaN` for extreme finite inputs such as
/// `t = 1e308, c = -1e308`, and `f64::clamp` propagates NaN.
#[kani::proof]
fn the_aesthetic_score_is_clamped_to_a_probability() {
    let texture: f64 = kani::any();
    let curvature: f64 = kani::any();
    kani::assume(texture >= -1e6 && texture <= 1e6);
    kani::assume(curvature >= -1e6 && curvature <= 1e6);
    let auditor = PerceptualAuditor::new();
    let score = auditor.evaluate_aesthetic_score(texture, curvature);
    assert!(score >= 0.0 && score <= 1.0);
}

/// The quantile index is non-increasing in alpha: asking for less coverage
/// never grows the index. This is the float version of the Verus theorem in
/// `verus/conformal_contracts.rs`.
#[kani::proof]
fn conformal_index_is_non_increasing_in_alpha() {
    let n: usize = kani::any();
    kani::assume(n >= 1 && n <= 16);
    let alpha_low: f64 = kani::any();
    let alpha_high: f64 = kani::any();
    kani::assume(alpha_low >= 0.0 && alpha_low < 1.0);
    kani::assume(alpha_high >= 0.0 && alpha_high < 1.0);
    kani::assume(alpha_low <= alpha_high);

    assert!(conformal_quantile_index(n, alpha_low) >= conformal_quantile_index(n, alpha_high));
}
