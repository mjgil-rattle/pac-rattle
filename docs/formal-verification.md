# Preliminary design: formal verification for the 3D pipeline

*Should we use Rattle, Lean (with Aeneas), Verus, Creusot, Kani, Dafny, F\* or
TLA+ — and if so, where?*

Status: **implemented** — phases 0–2 of §5 are in the tree (Kani, Verus,
proptest); phase 3 (Lean) is not. Scope: `pac-rattle` (Rust, the auditor) and
a companion Python converter that this pipeline is used from.

## What is in the tree

| Phase | Where | Result |
| --- | --- | --- |
| 0 — Kani | `kani/standalone.rs` (4 harnesses) · `scripts/run-kani.sh` | **4 verified, 0 failures** in ~1 s: the conformal index is inside `[0, n-1]`, is the maximum at α=0, is non-increasing in α, and the aesthetic score clamps into `[0,1]` |
| 1 — Verus | `verus/conformal_contracts.rs` · `scripts/run-verus.sh` | **18 verified, 0 errors**: the integer model of the quantile index — `index ∈ [0, n-1]`, monotone in α, maximum at α=0, and an executable model with the same shape as the `f64` code |
| 2 — proptest | `tests/proptest_geometry.rs` (9 tests) | volume = side³, winding 1 inside / 0 outside, scale-invariant topology, torus genus 1, welding, interval, quantile index — run in the normal `cargo test` |
| 3 — Lean | — | not done (optional) |

What the rig already found:

* **Kani**: `0.5 * t + 0.5 * c` overflows to `+inf + -inf = NaN` for extreme
  finite inputs (`t = 1e308, c = -1e308`) and `f64::clamp` propagates NaN —
  the harness therefore assumes the sane input range. Two candidate harnesses
  were dropped as intractable for CBMC: one that built a `Vec<f64>` through
  an iterator (unwind blow-up) and the Hoeffding `exp` check (98 s, and its
  failure was a NaN in the harness, not a counterexample).
* **Verus**: the `f64` code cannot be checked directly (no rounding model in
  vstd), so the contract is the integer model of `ceil((n+1)(1-α))` and the
  float implementation is tied to it by the exactness condition stated in the
  module header.

## 1. The question, restated

We have two pieces of software that make claims about 3D geometry:

| Artefact | Language | What it claims | Size |
| --- | --- | --- | --- |
| `pac-rattle` | Rust | nine contracts, a signed certificate, statistical bounds | ~4.5k lines, 198 tests |
| companion converter | Python + numpy + Pillow | a deterministic big→chibi warp, atlas, rig retarget, QA scores | ~2.5k lines of scripts |

The question is whether to add a formal verification tool from the list above
to either one. The honest answer needs three things: what could be *proved*,
what each tool actually does, and what it costs.

## 2. What there is to verify

### 2.1 `pac-rattle` (Rust) — the candidate

| Component | Claim | Risk if wrong | Provable? |
| --- | --- | --- | --- |
| `geom_mesh` predicates — orientation, manifold checks, self-intersection, ear clipping, wall thickness, winding number | "these triangles cross / this surface is closed / this is inside" | a wrong verdict on an asset | **partly** — index safety and loop invariants yes; the *geometry* runs on `f64` |
| volume / fill ratio | `V = Σ tetrahedra`, `fill = V / V_bbox` | a wrong fill verdict | arithmetic yes, the f64 rounding no |
| `core_stats`, `proofs` — Interval, conformal quantile, Hoeffding/Azuma exponents, Bradley–Terry margin | the bound formulas and their indices | an off-by-one makes the guarantee false | **yes** — small, pure, integer/SMT-friendly |
| `crypto_cert` — SHA-256 content hash, spec hash, Ed25519 sign/verify | tamper-evident receipt | forged certificate | **no** — comes from `sha2` / `ed25519-dalek`; verified by inspection, not by us |
| the pipeline contract — "a certificate is issued only if all nine audits pass" | the product invariant | a bad asset certified | **structurally** — it is the `?` chain in `verify_asset` |

### 2.2 The converter (Python) — not a candidate today

`convert_warp.py` is numpy/Pillow: array math, texture atlas, skin weights.
None of the listed tools can check Python. The numeric core (landmark warps,
weight normalisation, decimation) could be verified only after being extracted
to Rust — which is a refactor, not a verification task.

### 2.3 The limit that decides everything

**Floating-point geometry is not made correct by a prover.** The predicates in
`geom_mesh` are statements about real numbers evaluated in `f64`; SMT floats
are weak, and a proof would only establish that the float program does what
the float program does. The right tool for the geometric half is **exact
predicates** (Shewchuk's adaptive arithmetic) plus an oracle — not a theorem
prover. What a prover can give is the *other* half: safety, bounds, and the
arithmetic of the statistical layer.

## 3. The tools

| Tool | What it is | Works on | Strengths | Cost | Fit here |
| --- | --- | --- | --- | --- | --- |
| **Kani** | bounded model checking (CBMC) | existing Rust, no annotations | panics, overflow, out-of-bounds, bounded functional properties | **low**: `cargo kani`, one harness per function | **first** — safety of the code as it is |
| **Verus** | Rust with contracts, Z3 | Rust subset (a `verus!` module) | functional correctness of pure Rust | medium: rewrite the annotated functions, learn the dialect | **second** — the numeric core |
| **Aeneas + Lean** | Rust (pure subset) → Lean 4 model, prove there | pure Rust functions | full theorem proving over a functional model | **very high**: translations, Lean proofs, model-vs-code caveats | one showcase theorem, e.g. the conformal quantile |
| **Lean 4 alone** | proof assistant | maths, not code | the actual theorem (e.g. conformal coverage) | high | the paper, not the codebase |
| **Creusot** | Rust → Why3, separation logic | Rust contracts | mutable state, higher-order reasoning | high: Why3 ecosystem, thin docs | no — the code is pure functions; Verus is easier |
| **Dafny** | verification-aware language | Dafny — **not Rust** | excellent for algorithms | medium, but **re-implementation** → the verified Dafny and the shipping Rust drift | no |
| **F\*** | functional, refinement types | F\* — **not Rust** | HACL\*-grade crypto | medium, same drift problem | no |
| **TLA+** | temporal logic model checking | protocols, not programs | concurrency and distributed design | medium | only if a protocol appears (worker queue, MCP lifecycle) — nothing concurrent to check today |
| **Rattle** | Anthropic's verification-first systems language (bob is written in it; `bob_proved` proves safety, bounds, integer soundness) | **new code in Rattle** | safety by construction for a whole program | low for new code; young ecosystem; not Rust | watch — a candidate for a future rewrite, not for the existing crate |

## 4. Recommendation

### 4.1 Adopt, in this order

1. **Kani — now, one day.** Harnesses for the library surface: no panic, no
   overflow, no out-of-bounds on inputs of bounded size. Concretely:
   `conformal_quantile` index within `[0, n-1]` for `n ∈ 1..=64`,
   `α ∈ (0,1)`; `Interval::contains`; `genus()` on small meshes; the
   self-intersection loop on meshes up to N triangles; the ear-clipping loop.
   Cost: a `#[cfg(kani)]` module and a CI job. It catches the class of bug
   that `#[deny]` cannot (a slice index that is fine in tests and not in a
   corner case).
2. **Verus — when a claim needs to be true for *all* inputs.** The
   statistical layer is the right target: `compute_quantile` and the Hoeffding
   /Azuma exponent formulas are tiny, pure, and their correctness is a
   mathematical statement that SMT can finish. Do **not** port the float
   geometry to Verus.
3. **Lean / Aeneas — one showcase, optional.** If a claim from the design
   document is to be stated as a theorem — "split conformal with quantile
   ⌈(n+1)(1−α)⌉ covers with probability ≥ 1−α under exchangeability" — Lean 4
   is where it belongs. It proves the *mathematics*, not the shipping crate.

### 4.2 Do not adopt

- **Dafny and F\***: a verified re-implementation is a second source of truth.
  The shipping code is Rust; a Dafny twin would be verified and unused.
- **Creusot**: same target as Verus, steeper toolchain, no advantage for the
  pure functions here.
- **TLA+**: there is no concurrent protocol to model. Revisit if a job queue
  or the MCP server lifecycle grows concurrency.
- **Rattle**: not a verification tool for an existing Rust crate — an
  implementation language. Keep watching (bob shows it works for a modeller).

### 4.3 The cheaper things that give most of the value first

- **Property-based tests** (`proptest`) over the geometry predicates: an
  independent re-implementation (e.g. brute-force triangle pairs) as the oracle
  for the BVH path; `χ = V−E+F` invariants under regeneration; winding number
  = 1 inside / 0 outside for random points.
- **Exact predicates** for orientation and triangle intersection (Shewchuk
  adaptive arithmetic) — the real fix for geometric robustness, and no prover
  needed.
- **Differential testing** against a second implementation (trimesh / Blender)
  on the GLB corpus.
- **Fuzzing** the importer (glTF parsing has already produced three bugs:
  magic constant, unwelded vertices, float round-trip).

## 5. Phasing

| Phase | Work | Effort | Exit criterion |
| --- | --- | --- | --- |
| 0 | Kani harnesses for safety of the existing functions | done | 4 harnesses, `scripts/run-kani.sh` (not yet in CI — needs a kani-enabled image) |
| 1 | Verus contract module for `proofs`/`core_stats` | done | 18 verified: `quantile_index ∈ [0,n-1]` and monotone |
| 2 | proptest oracle suite for `geom_mesh` | done | 9 property tests, run by `cargo test` |
| 3 (optional) | Lean 4 statement of the conformal coverage theorem | 1–2 weeks | a machine-checked theorem, a paper appendix |
| 4 | Dafny model of the certificate signer/verifier, payload domain separation, malformed signatures, and downgrade rejection | done | `proof/CertificateVerifier.dfy`, `scripts/verify-dafny.sh` |
| watch | Rattle | — | revisit if a rewrite is ever on the table |

## 6. Decision

**Use Kani now, Verus for the statistical core, Lean only for the paper's
theorem. Skip Dafny, F\*, Creusot and TLA+ for the numeric/geometry core, and
treat Rattle as a future implementation-language option rather than a
verification tool.** One exception was later added: the certificate
verifier/signer policy gate is small enough to model in Dafny
(`proof/CertificateVerifier.dfy`). For the geometry itself the highest-value
investment is exact predicates and property-based oracles, not a prover.
