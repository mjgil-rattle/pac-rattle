# The verification rig — a demo

Three layers, one claim each:

| Layer | File | What it checks | Speed |
| --- | --- | --- | --- |
| **proptest** | `tests/proptest_geometry.rs` | the geometry predicates against independent oracles, on random inputs | seconds, in `cargo test` |
| **Verus** | `verus/conformal_contracts.rs` | the *mathematics* of the conformal quantile index (integer model) | seconds |
| **Kani** | `kani/standalone.rs` | the Rust code as written, bounded | ~1 s |

## Run it

```bash
scripts/demo-rig.sh
```

```
==============================================================
 1/3  property tests — independent oracles (proptest)
==============================================================
test interval_contains_is_the_closed_interval ... ok
test conformal_quantile_index_is_in_range ... ok
test a_scaled_cube_has_no_self_intersection ... ok
test topology_is_scale_invariant ... ok
test volume_scales_with_the_cube_side ... ok
test winding_number_is_one_inside_and_zero_outside ... ok
test two_disjoint_boxes_are_two_shells ... ok
test welding_an_unwelded_cube_restores_the_topology ... ok
test a_torus_is_genus_one ... ok
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.63s

==============================================================
 2/3  Verus — the integer model of the conformal quantile
==============================================================
verification results:: 18 verified, 0 errors

==============================================================
 3/3  Kani — the code as written (bounded model checking)
==============================================================
Verification Time: 0.6364999s

Manual Harness Summary:
Complete - 4 successfully verified harnesses, 0 failures, 4 total.

All three layers green.
```

## What each layer looks at

* **proptest** — random inputs, fixed oracles: the cube's volume is its
  side cubed; the winding number is 1 inside a closed cube and 0 outside; the
  topology is invariant under scale; a torus is genus 1; welding an unwelded
  cube restores χ = 2; the quantile index stays in range; `Interval::contains`
  is the closed interval. These run in normal CI.
* **Verus** — for **all** inputs (not sampled): the conformal quantile index
  `min(ceil((n+1)(1−α)), n) − 1` is in `[0, n−1]`, is non-increasing in α, and
  is the maximum at α = 0. Verus has no float rounding model, so the contract
  is the **integer model** with α = num/den; the float code is tied to it by
  the exactness condition in the module header.
* **Kani** — the **actual Rust code**: the same index property on `f64` for
  `n ≤ 16`, α ∈ [0,1), plus that the aesthetic score clamps into [0,1]. It
  found one real edge: `0.5·t + 0.5·c` is `+inf + −inf = NaN` for extreme
  finite inputs (`t = 1e308, c = −1e308`), and `f64::clamp` propagates NaN.

## What the rig catches — a mutation demo

**Mutation 1 — delete the `.min(n)` clamp in `conformal_quantile_index`.**

*Kani sees the real code* (`kani/standalone.rs` includes `src/proofs.rs` by
path), so the harness fails:

```
Manual Harness Summary:
Verification failed for - conformal_index_is_the_maximum_at_zero_alpha
Verification failed for - conformal_index_within_bounds
Complete - 2 successfully verified harnesses, 2 failures, 4 total.
```

with the check that broke:

```
assertion failed: index < n
  Location: kani/standalone.rs:36:5 in function conformal_index_within_bounds
```

*proptest sees it too* (the same function):

```
test conformal_quantile_index_is_in_range ... FAILED
test result: FAILED. 8 passed; 1 failed; ...
```

*Verus does not see it* — its contract is a **model** in a separate file, not
the Rust code. That is the cost of the integer formulation, and it is stated
in the module header.

**Mutation 2 — in the Verus model, make the `else` branch return `n`
instead of `n − 1`.**

```
verification results:: 15 verified, 3 errors
error: aborting due to 3 previous errors
```

The proof is not vacuous: breaking the model breaks the proof.

## What the rig does not do

* It cannot make the `f64` geometry correct — a prover only shows the float
  program does what the float program does. That half wants **exact
  predicates** and oracle-based tests (the proptest layer).
* Verus's contract is not attached to the shipping code; Kani's is.
* The Kani and Verus runs need their own toolchains (a pinned nightly + CBMC,
  and Verus + its z3), which are not cargo dependencies — hence the two
  scripts rather than CI steps. The hosted GitHub runner has neither.
