# PAC Rattle v2 — design and roadmap

Where the crate is, what the literature says, and how to get to a system that
certifies an asset the way an inspection body does: an exact verdict on what
can be decided exactly, an honest statistical statement on what cannot, and a
receipt a third party can check.

## Status (v0.5)

Phase 1 and the first two statistical fixes have landed:

| Item | Status |
| --- | --- |
| D1 genus, shells, edge accounting | **done** — `max_genus` in the spec; claims carry genus, shells, boundary and non-manifold edges |
| D3 self-intersection | **done** — BVH + edge/triangle + coplanar SAT, ear-clipped faces |
| D4 wall thickness | **done** — inward ray from each triangle centre; `min_wall_thickness_mm` in the spec |
| D6 generalized winding number | **done** — `winding_number` / `contains`, robust to imperfect orientation |
| S1 sampled cameras | **done (partly)** — each sampled camera selects the closest reference view |
| S2 mesh-dependent deformation | **done** — linear-blend skinning by inverse-square distance |
| S3 exchangeability | documented + a coverage experiment; the calibration set is still the toy set |
| S4 family-wise control | **done** — δ split three ways across the statistical contracts |
| Ed25519 signature | **done** — real signature over metadata + claims, verified against the named signer |
| Spec file | **done** — `spec::Spec`, a JSON contract hashed into the certificate; `audit <mesh> <out> [spec.json]` |
| Spec hash | **done** — the certificate carries the SHA-256 of the spec + reference silhouettes |
| Per-part Merkle root | **done (partial)** — `merkle_root` over per-part hashes, printed by the CLI for multi-part models |
| OBJ / STL import | **done** — the formats Bob loads; binary and ASCII STL, OBJ with all face index forms |
| MCP server | **done** — `pac-rattle-mcp`: audit, verify, inspect over stdio JSON-RPC |
| Draco / meshopt decoders | open — the 222 corpus files that need a codec |
| S3 real preference data | open — needs a real tournament/calibration set |
| Phase 5 research | open — adaptive-generation soundness, one combined confidence statement, human-correlated perceptual metrics, certifying a 3D field |

## Where we are

| Layer | Today |
| --- | --- |
| Deterministic | χ = 2, strict manifold (edges, orientation, vertex links, connectivity), dimension window, volumetric fill floor |
| Statistical | cross-view silhouette (Azuma–McDiarmid), pose deformability (PAC rate + L∞ peak), conformal aesthetic + Bradley–Terry |
| Import | glTF 2.0 binary, welded, per-part; simple mesh JSON |
| Certificate | `.pratt`: SHA-256 of the geometry, claims, the floor it was certified against, a signature |
| Evidence | 1,849 of 2,071 GLB files readable; 162 whole / 4,025 part genus-0 solids; 40 generated designs; the Bob gap set |

Known holes, in rough order of consequence:

1. **No self-intersection contract.** A model can be watertight, χ = 2 and still interpenetrate itself.
2. **Deformation is mesh-independent.** `compute_deformation_strain` depends only on joint rotations, so contract 6 measures the pose distribution, not the mesh.
3. **The signature is a MurmurHash3-64 digest** labelled `ED25519_SIG_`.
4. **The cross-view audit ignores the sampled cameras** — it always compares against the reference silhouette.
5. **The aesthetic contract is a toy**: ten fixed residuals and a `0.5·texture + 0.5·curvature` score.
6. **Three statistical contracts at δ = 0.05 each** give a family-wise false-pass rate near 14%, not 5%.
7. **A fixed calibration set is not exchangeable** with the asset being audited — the conformal guarantee does not hold as written.

## The literature

### Statistical foundations

| Paper | Why it matters here |
| --- | --- |
| Angelopoulos & Bates, [*A Gentle Introduction to Conformal Prediction and Distribution-Free Uncertainty Quantification*](https://arxiv.org/abs/2107.07511) (2021) | The guarantee behind contract 7: split conformal gives finite-sample coverage `1 − α` **under exchangeability**. `ConformalCalibrator::compute_quantile` already implements `⌈(n+1)(1−α)⌉`; what it lacks is an exchangeable calibration set. |
| Angelopoulos et al., [*Conformal Risk Control*](https://arxiv.org/abs/2208.02814) (2022) | Lets a contract bound a monotone loss (mean strain, mean silhouette error) instead of a single quantile — an alternative shape for contracts 5–7. |
| Howard et al., *Time-uniform, nonparametric, nonasymptotic confidence sequences* (Ann. Statist. 2021) | The anytime-valid version of our bounds. Our Azuma/Hoeffding bounds need `N` fixed in advance; a CI gate watching a stream of assets needs confidence sequences. |
| Hoeffding (1963); Azuma (1967); McDiarmid (1989) | The concentration inequalities behind contracts 5–6. Azuma–McDiarmid is the right one for **dependent** samples (camera views, poses). |
| Bradley & Terry (1952) | The preference model in contract 7 — correct in shape, untrained in practice. |

### Robust geometry

| Paper | Why it matters here |
| --- | --- |
| Jacobson, Kavan, Sorkine-Hornung, [*Robust Inside-Outside Segmentation using Generalized Winding Numbers*](https://doi.org/10.1145/2461912.2461916) (SIGGRAPH 2013) | Our inside/outside test is ray parity / signed volume, which needs a clean orientation. Generalized winding numbers stay correct on imperfect meshes — the right foundation for the fill ratio and for cavity detection. |
| Shewchuk, *Adaptive Precision Floating-Point Arithmetic and Fast Robust Geometric Predicates* (1997) | Exact predicates — the foundation any reliable self-intersection or arrangement test rests on. |
| Cherchi, Livesu, Scateni, Attene, *Fast and Robust Mesh Arrangements using Floating-Point Arithmetic* (SIGGRAPH Asia 2020) | Exact mesh arrangements/booleans in floating point: the algorithm family for resolving intersections, not just detecting them. |
| [*A Robust Approach to Detect Intersections between Triangles with Different Numerical Representations*](https://arxiv.org/abs/2507.08478) (2025) | Triangle–triangle intersection detection across numeric representations — the missing contract. |
| Huang et al., *ManifoldPlus* (2020) | Watertight manifold reconstruction from triangle soups: how to **repair** what the contracts reject. |
| [*A Characterization of 3D Printability*](https://arxiv.org/abs/2010.12930) (2020) | What a fabrication contract needs beyond watertightness (thickness, overhangs). |

### 3D representations

| Paper | Why it matters here |
| --- | --- |
| Park et al., [*DeepSDF*](https://arxiv.org/abs/1901.05103) (CVPR 2019) | The signed distance field as a shape representation — the 3D analogue of the 2D field in `docs/design.md`. |
| Wang et al., [*NeuS*](https://arxiv.org/abs/2106.10689) (NeurIPS 2021); Yariv et al., [*VolSDF*](https://arxiv.org/abs/2106.12052) (NeurIPS 2021) | Neural SDFs: how a 3D field is learned and queried. If a certified asset is an SDF rather than a mesh, the contracts become statements about the field. |
| Müller et al., [*Instant NGP*](https://arxiv.org/abs/2201.05989) (SIGGRAPH 2022) | Hash-grid evaluation — how to query a 3D field fast enough for per-vertex contracts. |

### Preference and perception

| Paper | Why it matters here |
| --- | --- |
| Xu et al., [*ImageReward*](https://arxiv.org/abs/2304.05977) (2023) | Learned human preference for T2I: the template for a real preference model behind Bradley–Terry. |
| Wu et al., [*DreamReward*](https://arxiv.org/abs/2403.14613) (2024) | Human preference for text-to-3D — the closest thing to a real calibration set for contract 7. |
| Xue et al., [*ULIP*](https://arxiv.org/abs/2212.05171) (CVPR 2023) | A unified 3D–language embedding: a candidate replacement for the `0.5·texture + 0.5·curvature` aesthetic score. |

## The design: three tiers

### Tier D — deterministic, exact

Every Tier D contract is a statement that can be decided exactly and does not
depend on a sample. A failure names the contract, the part and the geometry.

| | Contract | Status | Notes |
| --- | --- | --- | --- |
| D1 | **Topology**: χ, **genus**, components, **shell count** | extend | Record genus and shells; do not hard-fail on genus ≠ 0 unless the spec says so |
| D2 | **Manifold & orientation**: edge valence 2, vertex links single cycle, consistent winding | have | |
| D3 | **Self-intersection** | **new** | BVH over triangles + robust triangle–triangle test; the biggest missing contract |
| D4 | **Interior quality**: wall thickness, minimum feature, cavity detection | **new** | interior ray sampling; generalized winding numbers for inside/outside |
| D5 | Dimension window | have | |
| D6 | Volumetric fill floor | have | make the volume orientation-robust via GWN |
| D7 | Watertightness accounting | have | report boundary/non-manifold edge counts like Bob does, so a failure is diagnosable |

### Tier S — statistical, with an explicit hypothesis

| | Contract | Status | Notes |
| --- | --- | --- | --- |
| S1 | Cross-view silhouette consistency | fix | **use the sampled cameras** — project through each one |
| S2 | Pose deformability (PAC rate + L∞ peak) | fix | **mesh-dependent** linear-blend skinning strain |
| S3 | Perceptual quality | redesign | conformal over an **exchangeable** calibration set from a real benchmark (DreamReward / 3D Arena), or conformal risk control over a mean loss |
| S4 | Preference | keep | Bradley–Terry on real tournament data |

**Multiple testing.** Three statistical contracts at δ = 0.05 each give a
family-wise false-pass rate near 14%. Either spend α across the family
(Bonferroni, α/3), or switch to e-values / conformal risk control, which
compose.

### Tier C — the certificate

| Element | Status | Notes |
| --- | --- | --- |
| Self-describing claims | have | the floor is carried; the spec hash is next |
| **Spec file** | **new** | `*.spec.json`: dimension window, reference silhouettes, fill floor, strain ceiling, α, calibration id. The certificate records its hash; `verify` re-checks against it |
| **Real signature** | **new** | Ed25519 over the canonical payload; key id in the metadata |
| **Per-part Merkle root** | **new** | one leaf per part → an assembly certificate composes per-part certificates |
| Verifier | have | re-checks signature and claims; should re-derive what it can from the mesh |

## Roadmap

### Phase 1 — close the correctness gap (deterministic tier)

Deliverables: D3 self-intersection, D4 wall thickness + GWN inside/outside,
D1 genus/shell reporting, D7 edge accounting.
Tests: a self-intersecting torus knot and a bow-tie are rejected; a hollow
box is caught by thickness; the corpus survey gains three columns.
Exit: every deterministic claim is either proved or reported as a count, and
none depends on orientation.

### Phase 2 — make the statistics honest

Deliverables: S1 uses the cameras; S2 is mesh-dependent; S3 calibrated on
real preference data; family-wise control across S1–S4.
Tests: a coverage experiment — run the conformal interval over held-out
assets and check the empirical coverage against `1 − α`.
Exit: the certificate's statistical claims are true at the stated level.

### Phase 3 — make the artifact trustworthy

Deliverables: spec file format + hashing, Ed25519 signing + key id, per-part
Merkle root, verifier re-derivation, `.pratt` v5.
Exit: a third party can verify a certificate without re-running the build,
and tampering is detected (already true for claims).

### Phase 4 — the full system

Deliverables: `pac-rattle` as an MCP tool (an agent can generate → certify →
fix in one loop, the way Bob's agent loop works); import coverage
(Draco/meshopt → 2,071 files, plus OBJ/STL); a certificate registry; the
CI gate already runs.
Exit: an asset can go from generation to a signed receipt in one pipeline.

### Phase 5 — research

* Soundness under **adaptive generation** — the generator sees the verdict
  and can resample until it passes. This is the selection-bias problem, and
  it is the deepest open question for a paid-for-generation loop.
* Combining deterministic and statistical guarantees into **one confidence
  statement** per asset.
* Perceptual metrics that **correlate with humans** (ULIP / DreamReward) and
  can carry a conformal guarantee.
* **Certifying a 3D field** instead of a mesh (DeepSDF / NeuS): the contracts
  as statements about the zero level set.

## What to build first

1. **Self-intersection** — the one contract whose absence lets a broken model
   pass everything else.
2. **Mesh-dependent deformation** — the contract currently measures the pose
   distribution rather than the mesh.
3. **Spec file + real signature** — makes the receipt portable and
   trustworthy.
4. **Exchangeable conformal calibration** — makes the aesthetic claim mean
   something.

What this is not: PAC Rattle will not become a modeller, a renderer or a
material system — that is Bob's half. It stays the judge: exact where it can
be, statistical where it must be, and explicit about which is which.
