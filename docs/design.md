### Architecture & Thinking Review (Critique of v1)

Stepping back across our whole conversation—from why Rattle isn't a WebGPU engine, to contrasting Astra's visual loop with Rattle's proof-goal loop, to designing *Proof of Time*—there are **six real architectural flaws** in our v1 design that would either blow up your proof budget or miss the best parts of both worlds:

1. **Scope Explosion vs. Proof Cost (8 heterogeneous math domains is too wide for v1):**
* *The problem:* In v1, we mixed polar spirals ($\text{atan2}$), 3D Platonic projections, wallpaper groups, projective homography, transcendental gratings, recursive BSP trees, and escape-time fractals. Proving transcendentals ($\sin$, $\cos$, $\text{atan2}$) and recursive BSP spatial disjointness simultaneously in a brand-new proof assistant like AnTT will likely stall you on lemma plumbing before you render a single transition.
* *The fix:* Unify **every era under one common mathematical representation: a 2D Signed Distance & Scalar Field (`Field2D: (x, y) -> d`)** plus a verified palette mapper. Keep all 8 eras, but build them in **two tiers**: a Core 4 MVP using pure algebraic/polynomial/modular fields (zero trig required to ship the first end-to-end verified film), followed by 4 expansion eras once your `math.rt` polynomial/LUT lemmas are solid.


2. **Missing the "Hybrid Loop" (Rattle proves math, not beauty):**
* *The problem:* Earlier we noted that Rattle's `write → proof goals → fix` loop is deterministic, whereas Astra's `write → render → visually inspect` loop judges aesthetics. Our v1 task list had **no visual inspection gate**—you could spend days proving a contract for a transition that looks muddy, aliased, or boring on screen.
* *The fix:* Add an explicit **unproved preview / visual-tuning stage** (Rattle lets modules be marked unproved during iteration, and incremental dev builds target sub-100ms turnaround) *before* locking the AnTT contracts and proving the optimized implementation.


3. **Fixed-Point Q16.16 Range Hazard in Smoothstep & Mandelbrot:**
* *The problem:* In v1, we sketched `smoothstep(t)` in Q16.16 (`ONE = 65536`). Computing $2t^3$ directly in raw Q16.16 yields $2 \times (2^{16})^3 = 2^{49}$, which fits in `i64`, *unless* you multiply by canvas coordinates before shifting—where `i64` silently overflows and Rattle will rightly reject the build. Worse, Q16.16 only gives ~4.8 decimal digits of fraction, causing visible banding on Mandelbrot zooms and perspective divides.
* *The fix:* Split numeric types cleanly: use **`u16` normalized `[0, 65535]` (Q0.16)** for interpolation weights `t` and color channels, and **`i64` Q32.32** (or Rattle's verified IEEE-754 float path, which Anthropic's own ray tracer uses to bridge real-number physics down to floating point and SIMD) for spatial coordinates and fractals.


4. **Transition Morphism Mismatch (Blending a BSP tree into a Sine Wave):**
* *The problem:* You can't cleanly prove "non-overlapping rectangles" *during* an interpolation into a continuous Op-Art wave unless the output types match.
* *The fix:* Standardize every era's boundary output to a **Signed Distance Field $d(x, y)$ + Material ID**. Even the Mondrian/Bauhaus BSP era outputs the exact signed distance to its axis-aligned box grid; you prove rectangle disjointness/completeness on the *BSP generator*, and then every era-to-era transition uses **three small, reusable verified transition combinators** (SDF Morph, Domain Homography Warp, and Threshold Wipe) rather than 7 bespoke proofs.


5. **Ignoring Rattle's Known Threat-Model Quirks:**
* *The problem:* Anthropic's threat model explicitly notes three practical traps: (a) the initial self-hosting build takes multiple hours and heavy RAM + AVX2, (b) **stale proof cache files** have historically allowed AnTT to accept false statements, and (c) the front-end parser is trusted (unverified) and has had early bugs.
* *The fix:* Bake a **clean-cache verification pass** and a tiny **independent Python/Rust pixel-spot-check script** on the emitted `.ppm` stream into the final milestone so front-end parser quirks can't silently invert an image.


6. **Leaving Out Your Original WebGPU Goal:**
* *The problem:* You originally came in wanting WebGPU. Stopping at a static `.mp4` throws away interactivity.
* *The fix:* Add an optional **WebGPU Viewer stage** at the end—Rattle emits verified keyframes / distance-field textures (or verified geometry buffers) that a lightweight WebGPU viewer can scrub interactively, giving you both formal proof down to x86 bytes and real-time GPU presentation.



---

## Updated Design Document (v2): *Proof of Time*

### 1. System Overview & Philosophy

* **Architecture:** **Dual-Loop Pipeline.**
1. *Aesthetic Loop (Fast/Unproved):* Iterate on visual composition and framing using Rattle's fast incremental dev build (or reference preview) + frame inspection.
2. *Assurance Loop (AnTT Verified):* Lock human-readable mathematical specs in AnTT, write `requires` / `ensures` contracts and explicit loop invariants, and clear all compiler proof goals down to x86-64 Linux machine code.


* **Platform Constraints:** Single-process **x86-64 Linux** host with AVX2 (AVX-512 optional for proved `asm` fast paths), substantial RAM for the initial multi-hour self-hosting bootstrap, outputting raw `.ppm` frames over stdout to **FFmpeg** (and optionally exporting verified field textures to a WebGPU viewer).

### 2. Unified Mathematical Interface

Every era—regardless of historical period—implements the exact same mathematical signature over normalized canvas coordinates $(u, v) \in [-1, 1]^2$:


$$\text{Era}_k : (u, v) \mapsto (d, \text{palette\_t})$$


where $d$ is a clamped signed distance (or normalized scalar field) and $\text{palette\_t} \in [0, 1]$ drives color lookup in linear RGB / Oklab.

* **Numeric Strategy:**
* **Weights & Colors (`Q0.16` in `u32`/`u64`):** Exact `[0, 65536]` unit interval for `t`, `alpha`, and RGB blending—makes `t == 0` and `t == ONE` endpoint proofs trivial linear/polynomial arithmetic.
* **Spatial Math (`Q32.32` in `i64` with `i128`/widening helpers, or proved `f32`/`f64` modeled on `ray_tracer`):** Prevents banding in deep perspective and fractal iterations while keeping overflow proof goals clean.
* **Trig Avoidance:** Use **Chebyshev polynomial approximations** (with proven output bounds in $[-1, 1]$) instead of raw transcendental libraries for wave and spiral eras.



### 3. Phased 8-Era Curriculum (Ordered by Proof Complexity)

| Tier | Era | Artwork | Field Representation & Key Invariant |
| --- | --- | --- | --- |
| **Tier 1 (Algebraic MVP)** | **Era 2:** Antiquity | Platonic Solid Wireframe / Circle Packing | Exact Euclidean line-segment & circle SDFs (triangle inequality bound) |
| **Tier 1 (Algebraic MVP)** | **Era 4:** Renaissance | One-Point Linear Perspective Tiled Floor | Projective map $(u/z, v/z)$ with contract `z >= Z_MIN > 0` (no div-by-zero) |
| **Tier 1 (Algebraic MVP)** | **Era 6:** Bauhaus (1920s) | De Stijl / Mondrian BSP Grid | Axis-aligned box SDFs generated from BSP tree; proved disjoint & area-complete |
| **Tier 1 (Algebraic MVP)** | **Era 8:** Contemporary | Mandelbrot / Julia Escape Field | Bounded loop recurrence $z_{n+1} = z_n^2 + c$ with explicit loop invariant $\Vert{}z\Vert{} \le 2$ before escape |
| **Tier 2 (Polynomial / Symmetry)** | **Era 1:** Neolithic | Newgrange Triple Spiral | Polar radius polynomial / Chebyshev angle approximation SDF |
| **Tier 2 (Polynomial / Symmetry)** | **Era 3:** Islamic Golden Age | 8-/12-Fold Girih Star Rosette | Dihedral symmetry folding ($D_8 / D_{12}$ mirror planes) + polygon edge SDF |
| **Tier 2 (Polynomial / Symmetry)** | **Era 5:** 19th Century | Lissajous & Phyllotaxis | Parametric harmonic distance field via bounded Chebyshev sine |
| **Tier 2 (Polynomial / Symmetry)** | **Era 7:** Op Art (1960s) | Bridget Riley Wave Interference | Phase-modulated Chebyshev grating proved within `[0, ONE]` |

### 4. Three Reusable Verified Transition Combinators

Instead of writing 7 one-off transition proofs, prove **3 generic combinators** once and compose them across all 7 handoffs:

1. **`morph_sdf(field_a, field_b, t)`:**
* Blends any two fields via $\alpha = \text{smoothstep}(t) = 3t^2 - 2t^3$.
* *Proved Contract:* `t == 0 ==> result == field_a`, `t == ONE ==> result == field_b`, monotonicity/boundedness $0 \le \alpha \le \text{ONE}$.


2. **`warp_domain(field_a, field_b, H_t, t)`:**
* Interpolates coordinate transform $H_t(u, v) = (1-\alpha)I(u,v) + \alpha P(u,v)$ alongside field values.
* *Proved Contract:* Denominator strictly positive (`denom >= Z_MIN`), output coordinates clamped to valid domain before sampling.


3. **`partition_wipe(field_a, field_b, mask_sdf, t)`:**
* Uses a verified geometric SDF mask (e.g., expanding Bauhaus planes or concentric rings) to transition cleanly between structurally distinct eras while preserving exact endpoints at `t = 0` and `t = ONE`.



### 5. Updated Directory Structure & Safeguards

```text
examples/proof_of_time/
├── BUILD.bazel               # Targets: :preview (unproved fast iterate) and :render_verified
├── specs/
│   ├── field.antt            # Unified Field2D, Q0_16, Q32_32, Rgb8 definitions
│   ├── combinators.antt      # Specs for morph_sdf, warp_domain, partition_wipe
│   └── eras.antt             # Mathematical specs for Tier 1 & Tier 2 eras
├── proofs/
│   ├── arithmetic.antt       # Q0.16 / Q32.32 widening, Chebyshev & smoothstep bounds
│   ├── bsp_disjoint.antt     # Mondrian partition non-overlap & area sum proof
│   └── combinators.antt      # Endpoint exactness & domain safety proofs
├── src/
│   ├── main.rt               # Frame loop, Vec bounds-check-free buffer writes, PPM stdout
│   ├── math.rt               # Verified fixed-point/float ops, smoothstep, Chebyshev sin/cos
│   ├── combinators.rt        # Executable verified transition kernels (+ optional SIMD)
│   ├── eras_tier1.rt         # Antiquity, Renaissance, Bauhaus, Contemporary
│   └── eras_tier2.rt         # Neolithic, Islamic Girih, 19th-C Lissajous, Op Art
└── tools/
    ├── verify_frames.py      # Sanity-checks PPM headers & t=0/t=1 frame hashes (catches front-end quirks)
    └── webgpu_viewer/        # Optional lightweight viewer to scrub verified frames/SDFs interactively

```

### 6. Explicit Threat Model & Verification Hygiene

To align with Anthropic's published Rattle limitations:

* **Rule 1 (Contract-First):** Write AnTT specs and `requires`/`ensures` *before* `.rt` bodies, and never weaken a contract to force a build green—if a proof goal is false, fix the code.
* **Rule 2 (Clean-Cache Gate):** Because stale AnTT cache files have previously permitted false statements, run a clean Bazel verification build (`bazel clean` + full verified target) at each tier milestone.
* **Rule 3 (External Frame Oracle):** Because the Rattle source-to-MIR front end is trusted rather than proved, `tools/verify_frames.py` asserts that rendered frame `t=0` and `t=1` byte-match standalone single-era renders.

---

## Updated Implementation Task List

I have updated your checklist in place to reflect the two-tier rollout, unified field combinators, visual preview gate, and clean-cache verification checks:

For a quick walkthrough of how Rattle's repository (`rattle/`, `antt/`, and `x86-model/`), `requires`/`ensures` contracts, and verified `Vec` bounds-check elimination fit together in practice, check out [Anthropic Rattle in 6 Minutes](https://www.youtube.com/watch?v=KZW4Z11MnuM), which maps directly onto the contract and proof workflow used in this updated design.
