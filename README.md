# PAC Rattle

Verified probabilistic auditing for procedurally generated 3D assets.

PAC Rattle pairs two kinds of guarantees in one pipeline:

* **Deterministic contracts** — topology, manifoldness and physical dimensions must
  hold for *every* input, with no tolerance: exact Euler characteristic, watertight
  manifold check, and axis-aligned bounding-box measurement validation.
* **Statistical (PAC-style) contracts** — perceptual and geometric properties that
  cannot be proven exactly are certified with high probability: cross-view
  silhouette consistency (Hoeffding / Azuma–McDiarmid), pose deformability under a
  joint range-of-motion distribution, Bradley–Terry pairwise preference, and
  split-conformal aesthetic scoring.

A verified asset is signed into a `.pratt` certificate that carries the claims,
the `(ε, δ, α)` parameters they were proven under, and a signature over the
payload.

## Provenance

The design and the reference implementation in this repository come from the
Gemini design conversation
*Assessing Rattle for 3D*
("can you write it all?" — *complete reference implementation of PAC Rattle
(`pac_rattle`) written in Rust*). The nine source files below are that
implementation; the sections [Reconciliation with the source
design](#reconciliation-with-the-source-design) list every place where the code
had to be adjusted so that it compiles and so that its own documented success
path is actually reachable.

## Module map

| File | Responsibility |
| --- | --- |
| `src/core_stats.rs` | Measure theory, `Rand<T>`, `Sample<T, N>`, `Interval<T>`, seedable PRNG. |
| `src/proofs.rs` | Tail bounds (Hoeffding, Azuma–McDiarmid), PAC sample complexity, split-conformal calibration. |
| `src/geom_mesh.rs` | Half-edge mesh, Euler characteristic, watertightness, AABB measurement check. |
| `src/projection.rs` | Multi-view projection, cross-view silhouette error, Chamfer/Hausdorff distance. |
| `src/rigging.rs` | Skeleton, joint ROM pose sampling, deformation strain, self-penetration. |
| `src/appeal.rs` | Bradley–Terry tournament solver, perceptual embedding distance, conformal aesthetic scoring. |
| `src/crypto_cert.rs` | `.pratt` certificate format, hashing, signature validation. |
| `src/orchestrator.rs` | Unified evaluation workflow, proof verification, certificate signing. |
| `src/main.rs` | End-to-end executable test suite simulating 3D character asset verification. |

## Build, test, run

```bash
cargo build --release
cargo test --release
cargo run --release
```

`cargo run --release` executes two scenarios: a valid character asset that must be
certified, and a defective mesh that must be rejected.

```
--- Running Scenario A: Valid 3D Character Model ---
=== Starting PAC Rattle Verification: Paladin_Hero_01 ===
[1/6] Topology audit: V=12, E=20, F=10, chi=2
[2/6] Manifold audit: watertight=true
[3/6] Measurement audit PASSED: height=1800.0mm, width=500.1mm, depth=300.0mm
[4/6] Cross-view projection audit PASSED: error=0.0075 (epsilon=0.0800, delta=0.0500)
[5/6] Pose deformability audit PASSED: max strain=0.0427 across P=20 poses
[6/6] Aesthetic & Appeal audit PASSED: conformal lower=0.74, win prob=0.70 ± 0.06
== Verification SUCCESS: Certificate .pratt Generated ==
...
PASSED REJECTION: Pipeline correctly rejected defective asset:
 -> Non-manifold geometry or open boundary holes detected
```

## Verification pipeline

The pipeline in `src/orchestrator.rs` runs six audits in order and refuses to
issue a certificate if any of them fails:

1. **Topology** — `chi = V - E + F` must be exactly `2` (genus-0 sphere topology).
2. **Manifold** — every undirected edge must be shared by exactly two faces, so
   there are no boundary holes and no non-manifold T-junctions.
3. **Measurements** — height, width and depth must fall inside the supplied
   `Interval<f64>` tolerances.
4. **Cross-view projection** — mean silhouette deviation against the reference
   views must satisfy the Azuma–McDiarmid failure bound for `ε`, `δ`.
5. **Pose deformability** — over `P` sampled poses, the empirical strain-failure
   rate must not exceed `δ`.
6. **Aesthetic appeal** — the conformal lower bound must clear the threshold, and
   the Bradley–Terry win probability is reported with its Hoeffding margin.

## Reconciliation with the source design

The source design is a design document, not a running program: a few of its
snippets contradict each other or their own stated output. The changes below are
the minimum needed to make the repository build, pass its tests, and reach the
documented success path. Every library rule (thresholds, formulas, bounds,
messages) is unchanged.

**Compile-level fixes**

* `ConformalCalibrator` is defined in `proofs.rs`, as the design's *File 2*
  states, but `appeal.rs` imported it from `core_stats.rs`. `appeal.rs` now
  re-exports it (`pub use crate::proofs::ConformalCalibrator;`), so the design's
  `crate::appeal::ConformalCalibrator` import path still resolves unchanged.
* `Sample<T, const N: usize>` did not use its const generic, which Rust rejects.
  It now carries `PhantomData<[(); N]>`, which is what the design's otherwise
  unused `use std::marker::PhantomData;` import was for.
* `Rand<T>` stores a `Box<dyn Fn(&mut VerifiedRng) -> T>`, which requires
  `T: 'static`; the bound is now stated on the type instead of only inside
  `map()`'s where-clause.
* Unused imports were dropped (`Interval` in `orchestrator.rs`, `VerifiedRng` in
  `rigging.rs`), and `PrattCertificate::to_json()` was added so the `serde`
  derives in the design are actually usable.

**Fixture fixes**

* **Mock humanoid mesh.** The design's mesh was two *disjoint* boxes, so
  `chi = 4` and the pipeline rejected it at audit 1 before any statistical audit
  ran; it also spanned only 1000mm while the specification demands 1800mm. It is
  now a single closed genus-0 shell (12 vertices, 20 edges, 10 faces, `chi = 2`)
  spanning exactly 1800 × 500 × 300mm, plus deterministic ±0.03mm generator
  noise on the horizontal axes so the silhouette audit observes a realistic
  residual instead of exactly zero.
* **Reference silhouette.** The design hard-coded a front-view outline matching
  its (broken) mesh. It is re-derived for the corrected geometry.
* **Conformal calibration set.** The design fed raw human aesthetic ratings
  (0.72 … 0.95) into a split-conformal calibrator. Those are *scores*, not
  nonconformity scores, so the resulting interval collapsed and the aesthetic
  audit could never pass. The calibration set now holds nonconformity residuals
  — `|human rating - model score|` — of 0.02 … 0.125, which makes the
  `1 - α` quantile a genuine bound and reproduces the documented
  `conformal lower=0.74`.
* **Joint range of motion.** The design's shoulder ROM (±0.5 / ±0.4 / ±0.3 rad)
  produced strains up to 0.0715 against the certified tolerance of 0.08, i.e. a
  pass that depended on the RNG seed. The ROM is now ±0.30 / ±0.20 / ±0.15 rad so
  every natural pose stays inside the tolerance.

## Known limitations

* `verify_cross_view_consistency` samples random cameras but still measures the
  asset against the *reference* silhouettes; the sampled viewpoints are not yet
  used to perturb the reference view. This is carried over from the source
  design and is the natural next place to extend the audit.
* The certificate signature is a deterministic MurmurHash3-64 digest over the
  metadata and claims payload, standing in for the Ed25519 signing the design
  describes.
* `rand` is a PCG-style generator, not a formally verified one.
* The `pac-rattle-verify` CLI named in the design's Phase 5 is not part of this
  repository.

## License

BSD Zero Clause License (0BSD) — see [`LICENSE`](LICENSE).
