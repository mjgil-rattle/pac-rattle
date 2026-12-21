# What PAC Rattle is for

Two questions came out of the corpus survey: is this crate's real strength
generating assets from scratch, and what is the right way to use it?

## What the seven contracts actually assert

Read the contracts together and a shape emerges. Every one of them is anchored
on something the *caller supplies*:

| # | Contract | Anchored on |
| --- | --- | --- |
| 1 | `chi = 2` | the assumption that the asset is one closed genus-0 solid |
| 2 | manifold, no flap, one component | the same |
| 3 | height, width, depth in range | `MeasurementSpec` — a declared size |
| 4 | enclosed fill ratio above a floor | `MeasurementSpec` — a declared solidity |
| 5 | silhouette error ≤ ε | `reference_silhouettes` — a declared outline |
| 6 | pose strain (PAC + peak) | `rest_skeleton` — a declared rig |
| 7 | conformal aesthetic lower bound | `calibration_set` — a declared benchmark |

Not one of them says "this asset is good". They say "this asset matches the
specification it was measured against". The certificate is a statement
*relative to that specification* — which is why the volumetric floor had to be
moved into the certificate, and why a certificate without its spec is close to
vacuous.

## The evidence from 1,849 real assets

The GLB Atlas survey put the contracts in front of production game and
character models:

| | Whole models | Parts |
| --- | --- | --- |
| Examined | 1,849 | 10,206 |
| Watertight | 501 | 6,365 |
| Genus-0 and watertight | **162 (8.8%)** | **4,025 (39%)** |

Every rejection of a real asset was a topology or manifoldness failure, never
a judgement about quality. And the volumetric ratio spans 0.10 to 1.00 across
legitimate shapes, so the fill floor only means anything per asset class.

In other words: the contracts describe **a generated character**, not the
general asset domain. Production models are several parts, open shells, and
often genus-1.

## So — is its strength generation from scratch?

**Yes, but the precise statement is that its strength is the *contract plus
generator* pair.**

A generator written against the contracts — one that emits closed, welded,
genus-0 solids inside a declared envelope — gets a certificate that says
exactly what was proven: this topology, these dimensions, this fill, this
silhouette agreement, this deformation bound. Change the geometry and the
content hash and the claims change with it, so the certificate is also a
diffable record of the asset's shape.

Used as a *forensic* judge of arbitrary third-party assets, it is the wrong
tool: there is no declared spec, no reference silhouette, no calibration set,
and the assets are usually not single closed genus-0 solids anyway.

## The best way to use it

1. **Put it in the generation loop.** A generator proposes, the auditor
   certifies or rejects, and the rejection *names the contract that broke*.
   That message is the feedback signal.
2. **Declare the spec before the asset.** `MeasurementSpec` (size + fill
   floor) and the reference silhouettes *are* the contract. Deriving them
   from the asset itself — which the CLI does for `.glb` inputs so that a
   model gets a self-consistent audit — makes the dimensional check
   tautological. It is right for "is this shape well-formed at all?", and
   wrong for "does this match what we ordered?".
3. **Audit parts, not models.** 4,025 of 10,206 parts are genus-0 against 162
   of 1,849 whole models. A character is a collection of solids; audit the
   solids.
4. **Use the certificate as a regression record.** The content hash names the
   geometry (not just the topology counts), and the claims change when the
   geometry does.
5. **Do not treat it as a security boundary.** The signature is a
   MurmurHash3-64 digest standing in for Ed25519, the deformation model is
   independent of the mesh, and the aesthetic calibration is a fixed toy
   set. It is a design artifact, honest about what it measures and explicit
   about what it does not.

## Where it would have to change to serve other domains

* **Record the genus instead of demanding 2.** A torus is a perfectly good
  solid; refusing it is a choice, not a theorem.
* **Per part by default.** The contract would run over a list of solids
  rather than one surface.
* **The fill ratio as a report, not a gate**, unless the floor is
  calibrated for the asset class.
* **A fabrication contract set** for a printing pipeline: closed surface,
  wall thickness, self-intersection. The fill ratio is one part of that and
  the other six contracts are not.

# How the glTF reader should be built

The reader started as a minimal `.glb` parser. What the corpus taught is that
the *shape of the API* matters more than the parser.

## An import layer, not a parser in the core

`src/import.rs` now owns what "an imported asset" means:

```rust
pub struct Imported {
    pub format: Format,        // GltfBinary | MeshJson
    pub parts: Vec<Part>,      // named, world-space, welded
    pub notes: Vec<String>,    // "welded 15738 vertex references to 5292 positions"
}
impl Imported {
    pub fn load(path) -> Result<Imported, String>;
    pub fn merged(&self) -> Mesh;     // welded across parts too
}
```

Four decisions follow from the evidence:

* **The unit is the Part, not the model.** The survey shows the whole-model
  question is the wrong one for real assets, so the import returns parts and
  the caller decides. `merged()` is there for the whole-model audit.
* **Welding belongs to the import.** A glTF asset is unwelded (only ~27–34%
  of vertex references are distinct positions), and the Euler characteristic
  of an unwelded cube is 6. It is done once, here, and recorded in `notes` —
  not re-implemented in every caller.
* **Unsupported features are reported as data.** A compressed asset returns
  an error naming the extension (`meshopt compression`, `Draco compression`)
  rather than a buffer offset; what the import did to the geometry is in
  `notes`.
* **Normalised accessors are dequantised.** `KHR_mesh_quantization` stores
  positions as normalised integers; read raw, a `u16` position of 1.0
  becomes 65535. Six files in the corpus are quantised without also being
  compressed.

## Why the reader stays hand-written

The `gltf` crate is the standard Rust reader and would be the obvious
alternative. The corpus argues against it here:

* 1,846 of 2,071 files are plain float32 positions with indices — the ~500
  lines in `src/gltf.rs` cover them, and the audit needs nothing else from
  the format (no materials, UVs, textures or animation).
* The 222 unreadable files need **Draco or meshopt** — codecs the `gltf`
  crate does not provide either (they sit behind extra C++/Rust crates).
* The crate is not in this environment's cargo cache and would pull a
  fifteen-crate tree for what is a small, tested job.

If codec support is wanted later, it should be an optional feature or an
out-of-process step (`gltf-transform`), not a dependency of the core.

## The one piece of metadata worth using

363 of the 2,071 files carry a **skin**, and 499 carry animations. A skin's
joints are a real skeleton — the thing contract 6 currently takes from the
synthetic `Skeleton::humanoid_rest()`. Wiring a skin's joints into
`rest_skeleton` is the one place where reading more of the glTF format would
make a contract mean more.
