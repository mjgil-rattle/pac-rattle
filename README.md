# PAC Rattle

[![License: 0BSD](https://img.shields.io/badge/license-0BSD-blue.svg)](LICENSE)
[![Rust 1.94.1](https://img.shields.io/badge/rust-1.94.1-orange.svg)](rust-toolchain.toml)
[![CI](https://github.com/mjgil-rattle/pac-rattle/actions/workflows/ci.yml/badge.svg)](https://github.com/mjgil-rattle/pac-rattle/actions/workflows/ci.yml)

Repository: <https://github.com/mjgil-rattle/pac-rattle>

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

> **Name note.** This project is *PAC Rattle* (`pac-rattle`, probabilistic
> auditing contracts). It is unrelated to Anthropic's Rattle, a SIMD/float
> language used for other verification work. The shared word "Rattle" is a
> coincidence.

The design and the reference implementation in this repository come from the
Gemini design conversation *Assessing Rattle for 3D* ("can you write it all?" —
*complete reference implementation of PAC Rattle (`pac_rattle`) written in
Rust*). The nine files of the design are the
library modules in the [module map](#module-map) plus `src/main.rs`; the
sections [Reconciliation with the source design](#reconciliation-with-the-source-design)
list every place where the code had to be adjusted so that it compiles and so
that its own documented success path is actually reachable.

The library surface, the `pac-rattle-verify` command line tool, the CI
pipelines, and the pinned toolchain are additions on top of that design: they
implement the design's own Phase 5 and operational milestones without changing
any library rule.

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
| `src/lib.rs` | Library root: publishes the modules above as the `pac_rattle` crate. |
| `src/bin/pac-rattle-verify.rs` | Phase 5 CLI: inspect, verify, audit, and sample generation for `.pratt` certificates. |
| `tests/cli.rs` | End-to-end tests that drive the `pac-rattle-verify` binary as a subprocess. |
| `tests/pipeline.rs` | Integration tests for the nine-stage certification pipeline and its rejection paths. |
| `tests/properties.rs` | Seeded invariant sweeps over the PRNG, the tail bounds, the conformal calibrator, and the pose ROM. |
| `tests/mesh_json.rs` | Mesh JSON format tests: round trips, malformed payloads, and dangling face indices. |
| `tests/common/mod.rs` | Shared deterministic fixtures for the integration suites. |
| `src/gltf.rs` | glTF 2.0 binary reader: extracts scene triangles with node transforms, linear blend skinning (`JOINTS_0`, `WEIGHTS_0`, `inverseBindMatrices`), and optional `G_root` auto-leveling. |
| `src/gltf_notes.rs` | Summarizes glTF metadata notes (skinning, animations, materials, textures, and primitive attributes including `COLOR_0`). |
| `src/report.rs` | Non-fatal topology/shell summary (`micro_shells`, `largest_shell_face_pct`) and normalized mesh comparison (exact point-to-triangle Chamfer/Hausdorff and `24³` volumetric IoU). |
| `src/import.rs` | Import layer: glTF binary, OBJ, STL and mesh JSON; per-part welding; notes about what the import did. |
| `src/generate.rs` | Ten procedural designs written against the contracts. |
| `src/minimal.rs` | Ten minimal closed genus-0 solids. |
| `examples/structure_gallery.rs` | Generates representative 3D structures and audits each against the pipeline. |
| `examples/glb_survey.rs` | Surveys a corpus of real `.glb` assets against the contracts. |
| `examples/from_scratch.rs` | Certifies the ten procedural designs end to end. |
| `examples/character_audit.rs` | Audits ten complex characters part by part. |
| `examples/minimal_solids.rs` | Certifies the ten minimal solids. |
| `examples/bob_gaps.rs` | Ten things Bob cannot do that PAC Rattle can. |
| `src/bin/pac-rattle-mcp.rs` | An MCP server: `pac_rattle_audit`, `pac_rattle_verify`, `pac_rattle_inspect` over stdio. |
| `docs/structure-gallery.md` | What the gallery shows about the limits of a 2D verified field. |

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

## Command line tool (`pac-rattle-verify`)

The Phase 5 tool turns the pipeline into an operable utility: it audits a mesh,
signs a `.pratt` certificate, and re-checks that certificate's signature and
every PAC claim.

```bash
# Generate a compliant reference humanoid mesh for a quick start.
pac-rattle-verify generate-sample sample_humanoid.json

# Run the full 9-stage audit and sign the certificate.
pac-rattle-verify audit sample_humanoid.json paladin.pratt

# Pretty-print the certificate metadata and claims.
pac-rattle-verify inspect paladin.pratt

# Verify the signature and re-check every PAC claim (non-zero exit on failure).
pac-rattle-verify verify paladin.pratt
```

| Command | Effect |
| --- | --- |
| `generate-sample <mesh.json>` | Writes a genus-0, watertight humanoid mesh that satisfies the default measurement spec. |
| `audit <mesh> <out.pratt> [spec.json]` | Runs the nine audits against a specification (reference, derived for a glTF model, or a spec file); writes a signed certificate, or exits non-zero without writing one. |
| `inspect <file.pratt>` | Prints the asset metadata, the measured dimensions, and the `(ε, δ, α)` bounds each claim was proven under. |
| `verify <file.pratt>` | Checks the certificate signature and each claim: topology, manifoldness, projection error, deformation strain, and the conformal aesthetic lower bound. |
| `report <mesh> [--json] [--level-root]` | Prints a non-fatal full topology, manifoldness, volumetric fill-ratio, and per-shell report (with optional `G_root` auto-leveling and JSON output). |
| `compare <ref> <cand> [--json] [--level-root]` | Compares two meshes with exact point-to-triangle Chamfer/Hausdorff distances, fill-ratio delta, and `24³` volumetric IoU (with optional `G_root` auto-leveling). |

The audit command uses the reference measurement spec (1800 × 500 × 300mm within
the documented tolerances), the front-view reference silhouette, the conformal
calibration set, and the humanoid rest skeleton. The Bradley-Terry claim is
backed by a 420–180 tournament record.

## Test suite

`cargo test --locked` runs the whole suite. The unit tests live beside the code
they cover; the integration suites drive the crate the way a consumer does.

| Suite | What it covers |
| --- | --- |
| `src/*.rs` unit tests | The PRNG, the tail bounds, the conformal calibrator, mesh topology, projection error, the joint ROM, the Bradley-Terry solver, the certificate format, and the pipeline itself. |
| `tests/pipeline.rs` | The pipeline certifies a compliant asset, and refuses each class of non-compliant asset with its own reason: wrong topology, an open surface, out-of-tolerance dimensions, and a malformed mesh. Also covers determinism across repeated audits and signature breakage under every tampered field. |
| `tests/properties.rs` | Seeded sweeps: the PRNG is reproducible and stays in range, sample complexity grows as the requirement tightens, the conformal quantile is monotone in `α`, the Bradley-Terry probabilities complement, every natural pose stays inside the certified strain tolerance, and the projection audit accepts a matching asset across many camera sets. |
| `tests/mesh_json.rs` | The mesh JSON format: lossless round trips, readable rejections of malformed payloads, and the distinction between a parse error and a semantically dangling face index. |
| `tests/cli.rs` | The binary as a subprocess: every command, the exit codes, the missing-argument and missing-file paths, the full certification loop, tamper detection, and each violated claim checked independently of the signature. |
| `tests/gltf.rs` | The glTF 2.0 binary reader: node transforms, primitives, indices, and malformed inputs built as real small binaries. |
| `tests/gltf_skinning_and_leveling.rs` | Linear blend skinning (`JOINTS_0`, `WEIGHTS_0`, `inverseBindMatrices`) and `G_root` auto-leveling notes. |
| `tests/report_and_gltf_notes.rs` | Non-fatal report and comparison output, micro-shells, and import notes. |
| `tests/proptest_geometry.rs` | Property-based oracles for volume, winding number, genus, scale invariance, welding, and the conformal quantile index. |

Every fixture in `tests/common/mod.rs` is deterministic, so a failing assertion
always points at the behaviour under test rather than at a flaky input.

## Formal verification

[`docs/formal-verification.md`](docs/formal-verification.md) is a preliminary
design on whether to use formal verification tools (Kani, Verus, Lean/Aeneas,
Creusot, Dafny, F*, TLA+, Rattle) on this crate — what is worth proving, what
each tool does, and the recommendation.

## Verification rig

The formal-verification rig from [`docs/formal-verification.md`](docs/formal-verification.md)
is implemented: Kani harnesses (`kani/standalone.rs`, `scripts/run-kani.sh`),
Verus contracts (`verus/conformal_contracts.rs`, `scripts/run-verus.sh`),
property-based oracles (`tests/proptest_geometry.rs`), and a Dafny model of the
shipped certificate signer/verifier and policy gates
(`proof/CertificateVerifier.dfy`, `scripts/verify-dafny.sh`). The shipped
verifier (`pac-rattle-verify verify` and the MCP verify tool) also rejects
downgraded certificates whose signed `(ε, δ, α)`-derived bounds or claims fall
outside the published policy, and rejects non-finite claim values.

```bash
scripts/demo-rig.sh          # the existing Rust proof rig, with transcripts
scripts/verify-dafny.sh      # the certificate-verifier Dafny model
```

[`docs/verification-demo.md`](docs/verification-demo.md) shows what each layer
looks at and a mutation the rig catches.

## Roadmap

[`docs/roadmap-v2.md`](docs/roadmap-v2.md) sets out where the crate is, the
literature it draws on (conformal prediction, generalized winding numbers,
robust arrangements, neural SDFs, human-preference models), the v2 design
(three tiers of contracts), and a five-phase roadmap.

## MCP server

`pac-rattle-mcp` speaks JSON-RPC 2.0 over stdio, one message per line, with
three tools: `pac_rattle_audit` (run the nine contracts and return the
certificate summary, optionally writing the `.pratt`), `pac_rattle_verify` and
`pac_rattle_inspect`. Every tool returns a concise text block plus
`structuredContent` with the same fields (`certified`, `claims`,
`signature_valid`, `valid`, ...), so an agent can consume the verdict without
parsing prose; `tools/list` documents every argument. The server caches
imported meshes and their derived pipelines by path, size and modification
time, so repeated audits of the same asset skip the import.

```bash
cargo build --release --bin pac-rattle-mcp
```

## What this is for

The contracts are a *specification checker*: they certify that an asset
matches the specification it was measured against. They are at their best in a
generation loop, where the generator is written against the contracts, and
they are not a forensic judge of arbitrary third-party assets.
[`docs/scope.md`](docs/scope.md) sets out the evidence for that and describes
how the glTF import layer is put together.

## Real assets

The CLI reads glTF 2.0 binaries as well as the simple mesh JSON:

```bash
pac-rattle-verify audit model.glb out.pratt
pac-rattle-verify verify out.pratt
```

A model is audited against a specification derived from itself — its own
bounding box and its own front projection — because a production asset is not
the reference humanoid. The volumetric floor is reported rather than gated,
since it has to be calibrated against the shape the asset is supposed to have.

`examples/glb_survey.rs` measures a whole corpus:

```bash
cargo run --release --example glb_survey -- <directory>
```

Against the 2,071 `.glb` files of the GLB Atlas, 1,849 are readable (the rest
need Draco or meshopt decoding) and **162** would be certified outright once
their vertices are welded — 501 are watertight and 4,025 of their 10,206 parts
are genus-0 on their own. Welding matters: a glTF exporter leaves every
triangle with its own copy of each corner, and without it the Euler
characteristic measures the vertex layout rather than the shape. The write-up
is in [`docs/glb-corpus-survey.md`](docs/glb-corpus-survey.md).

## Ten assets from scratch

`src/generate.rs` holds ten procedural designs — a sphere, a capsule, a barrel,
a vase, a teardrop, a hexagonal prism, an obelisk, a pyramid, a star badge and
a gem — each built from a handful of numbers and certified against the
specification those same numbers declare:

```bash
cargo run --release --example from_scratch
```

All ten are certified. [`docs/from-scratch.md`](docs/from-scratch.md) shows
how the ring-stack lofting works and what each design declares.

## Complex characters and minimal solids

Two more collections sit alongside the from-scratch designs:

* **Ten complex characters**, half from our three.js renders and half
  downloaded from GitHub, audited **part by part** — the whole-model Euler
  characteristic of a 90-part character is not a topology judgement.
  66–102 parts per three.js character are closed genus-0 solids, and every
  character has a certified solid part. See
  [`docs/characters.md`](docs/characters.md):

  ```bash
  cargo run --release --example character_audit -- <models-root>
  ```

* **Ten minimal solids** — the smallest closed genus-0 polyhedra, 4 to 8
  vertices — the things a 2D field cannot see (faces, volume, closedness)
  that the contracts can certify. See
  [`docs/minimal-solids.md`](docs/minimal-solids.md):

  ```bash
  cargo run --release --example minimal_solids
  ```

## What Bob cannot do

[Bob](https://github.com/Bndrwe/bob) is a 3D modelling and path tracing engine
for AI agents, written in Anthropic's Rattle. `examples/bob_gaps.rs` runs ten
things the seven contracts check that Bob's documented checks do not — GLB
import, a dimension tolerance, a reference outline, a multi-view bound, pose
deformability and its peak ceiling, conformal aesthetic, Bradley–Terry, a
volumetric floor, and a signed certificate. See
[`docs/bob-gaps.md`](docs/bob-gaps.md).

```bash
cargo run --release --example bob_gaps
```

## Structure gallery

`examples/structure_gallery.rs` generates a set of representative 3D
structures, audits each against the pipeline, and measures what a two
dimensional verified field could and could not tell apart:

```bash
cargo run --release --example structure_gallery
```

The findings are written up in [`docs/structure-gallery.md`](docs/structure-gallery.md).
In short: a genus-0, watertight, dimensionally compliant hollow block and a
solid block are *indistinguishable* to a 2D field — every sampled ray hits both
at the same depth — and PAC Rattle certifies both of them, because none of its
deterministic contracts asks whether a body is solid.

## Continuous integration

GitHub Actions runs the gates on every push and pull request to `main`, and on
manual dispatch (`.github/workflows/ci.yml`):

* `lint` — `cargo fmt --all -- --check` and
  `cargo clippy --locked --all-targets --all-features -- -D warnings`.
* `test` — `cargo test --locked --all-targets` and `cargo test --locked --doc`
  in both debug and release profiles.
* `build` — a release build of all targets, an end-to-end smoke test of the
  `pac-rattle-verify` CLI, and the deterministic examples (`structure_gallery`,
  `from_scratch`, `minimal_solids`, `bob_gaps`).
* `proof` — verifies the Dafny model of the certificate signer/verifier
  (`proof/CertificateVerifier.dfy`) with Dafny 4.11.0 and z3.

The workflow pins the toolchain to the version in `rust-toolchain.toml`. That
pin is load-bearing rather than cosmetic: the certificate signature is a digest
over the `Debug` rendering of the claims payload, so the compiler version is
part of the artifact contract.

## Verification pipeline

The pipeline in `src/orchestrator.rs` runs nine audits in order and refuses to
issue a certificate if any of them fails:

1. **Topology** — the genus must not exceed `max_genus` (0 by default: a
   genus-0 solid); the audit also records the shell count, the boundary edges
   and the non-manifold edges.
2. **Manifold, flaps and junctions** — every undirected edge must be shared by
   exactly two faces, every edge must be traversed once in each direction, the
   faces around each vertex must form a single cycle, and the surface must be a
   single connected component.
3. **Self-intersection** — no two non-adjacent triangles may cross.
4. **Measurements** — height, width and depth must fall inside the supplied
   `Interval<f64>` tolerances.
5. **Volumetric integrity** — the enclosed volume must fill at least
   `min_volumetric_ratio` of its bounding box.
6. **Wall thickness** — the thinnest wall, measured by an inward ray from each
   triangle centre, must clear `min_wall_thickness_mm`.
7. **Cross-view projection** — mean silhouette deviation against the reference
   views must satisfy the Azuma–McDiarmid failure bound. Each sampled camera
   selects the reference outline that looks closest to it.
8. **Pose deformability** — over `P` sampled poses, the empirical strain-failure
   rate must not exceed `δ`, *and* no single pose may exceed the L-infinity
   peak ceiling. The strain is linear-blend skinning.
9. **Aesthetic appeal** — the conformal lower bound must clear the threshold, and
   the Bradley–Terry win probability is reported with its Hoeffding margin.

Contracts 1–6 are deterministic: they hold for every input or the certificate
is not issued. Contracts 7–9 are statistical: the family-wise `δ` is split
three ways across them (Bonferroni), so the chance that any of them passes a
bad asset stays at `δ`.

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

**Phase 5 additions**

* **Library and binaries.** The design shipped nine files as a single executable.
  They are now the `pac_rattle` library (`src/lib.rs` plus the modules), so
  the reference demo (`src/main.rs`) and the Phase 5 CLI
  (`src/bin/pac-rattle-verify.rs`) drive the same pipeline instead of two
  copies of it.
* **Mesh serialization.** `Mesh` and `Point3D` now derive `Serialize` and
  `Deserialize`, which the CLI needs to read a mesh from disk and write the
  sample mesh back out. No library rule depends on it.
* **Malformed input guard.** The CLI reads meshes from files the project does
  not control, and a face index that does not address a vertex made the
  deformation audit panic. The pipeline now rejects such a mesh up front with
  a reported reason instead of aborting the process.
* **Face winding.** The reference humanoid's five side and cap faces were wound
  the wrong way round. The enclosed volume happened to come out right, but the
  surface was not coherently oriented, so the strict orientation check now
  rejects it. All four copies of that fixture are corrected.
* **The seventh deterministic contract.** The closed surface is now measured,
  not just counted: `Mesh::compute_signed_volume` integrates the signed
  tetrahedron volumes, and `MeasurementSpec::min_volumetric_ratio` gates the
  result. The strict topology audit also gained a vertex-link check, which
  catches a bow-tie junction that the edge-incidence rule alone cannot see, and
  the deformation audit gained an L-infinity peak ceiling so that a single rare
  tearing pose is refused rather than averaged away.
* **Toolchain pin.** `rust-toolchain.toml` pins the compiler to `1.94.1`
  because the certificate signature digests the `Debug` rendering of the claims
  payload; a different compiler could produce a different signature for the
  same asset.
* **Lint fixes.** `base.min(1.0).max(0.0)` became `base.clamp(0.0, 1.0)`,
  `PerceptualAuditor` gained the `Default` implementation `clippy` asks for, and
  `verify_asset` carries a scoped `too_many_arguments` allowance because its
  signature is the design's own certification contract. No threshold, formula,
  bound, or message changed.

## Known limitations

* `verify_cross_view_consistency` samples random cameras but still measures the
  asset against the *reference* silhouettes; the sampled viewpoints are not yet
  used to perturb the reference view. This is carried over from the source
  design and is the natural next place to extend the audit.
* The certificate carries a real Ed25519 signature over its metadata and claims
  (with the SHA-256 of the specification it was certified against), and a
  verifier checks it against the public key the certificate names. The
  reference pipeline signs with a published development key: that makes a
  certificate *self-consistent* — tampering is detected — not *trusted*. A
  deployment replaces the key with its own.
* The volumetric ratio is a property of the *shape*, not of the mesh, so the
  seventh contract's floor has to be calibrated per asset class. A solid block
  fills 1.00 of its bounding box, a hollow one 0.70, a sphere 0.49 and the
  reference tapered humanoid 0.47: no single global floor separates a hollow
  cheat from a legitimate shape. The floor therefore lives in the asset
  specification, and the contract catches a hollow cheat only against a
  specification that states the expected shape. See
  [`docs/structure-gallery.md`](docs/structure-gallery.md).
* `rand` is a PCG-style generator, not a formally verified one.
* `compute_deformation_strain` is linear-blend skinning with inverse-square
  weights: it depends on where the vertices are, but it is a deformation model,
  not elastic simulation.
* A glTF asset is usually *unwelded*: every triangle carries its own copy of
  each corner. The topology contracts are statements about the surface, so
  the loader welds vertices that share a position before they are asked.
  Without that step the Euler characteristic measures the vertex indexing
  rather than the shape; see
  [`docs/glb-corpus-survey.md`](docs/glb-corpus-survey.md).
* The `pac-rattle-verify` CLI implements the design's Phase 5 surface, but its
  audit command takes the measurement spec, reference silhouette, and calibration
  set from the built-in reference configuration rather than from the command
  line; the design does not specify flags for them.

## License

BSD Zero Clause License (0BSD) — see [`LICENSE`](LICENSE).
