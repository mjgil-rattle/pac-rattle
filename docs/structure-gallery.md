# Structure gallery: what a 2D verified field cannot do to a 3D structure

This is the write-up of `examples/structure_gallery.rs`. It answers a concrete
question about the Rattle design in [`design.md`](./design.md): that design
unifies all eight eras under a single signature

```text
Era_k : (u, v) -> (d, palette_t)        (u, v) in [-1, 1]^2
```

over the normalised canvas, where `d` is a clamped signed distance and
`palette_t` selects a colour. Every era in the design — the Platonic wireframe,
the perspective floor, the Mondrian BSP grid, the Mandelbrot escape field, the
Newgrange spiral, the Girih rosette, the Lissajous field, the Riley grating — is
therefore a *two-dimensional* object.

So: take some simple, representative 3D structures. Which of them can such a
design express, and which can it not?

```bash
cargo run --release --example structure_gallery
```

The example writes every mesh to `target/structure-gallery/` as JSON, so each
one can also be fed to the CLI directly:

```bash
cargo run --bin pac-rattle-verify -- audit target/structure-gallery/torus.json torus.pratt
```

## The gallery

Each structure is audited by the PAC Rattle pipeline. The audit deliberately
uses a measurement spec and a reference silhouette derived from the mesh
itself, so the verdict isolates the *topological* contract and a rejection is
never a size mismatch.

| Structure | V | E | F | chi | Manifold | Fill | PAC Rattle verdict |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `reference_humanoid` | 12 | 20 | 10 | 2 | yes | 0.470 | **CERTIFIED** |
| `solid_cube` | 8 | 12 | 6 | 2 | yes | 1.000 | **CERTIFIED** |
| `hollow_open_cube` | 16 | 28 | 14 | 2 | yes | 0.698 | **CERTIFIED** |
| `uv_sphere` | 114 | 240 | 128 | 2 | yes | 0.491 | **CERTIFIED** |
| `torus` | 512 | 1024 | 512 | 0 | yes | 0.488 | rejected: topology |
| `trefoil_tube` | 2160 | 4320 | 2160 | 0 | yes | 0.134 | rejected: topology |
| `helix_spring` | 2160 | 4320 | 2160 | 0 | yes | 0.099 | rejected: topology |
| `klein_bottle` | 512 | 1024 | 512 | 0 | yes | 0.267 | rejected: topology |
| `mobius_strip` | 256 | 480 | 224 | 0 | no | 0.236 | rejected: topology |
| `non_manifold_edge` | 10 | 15 | 7 | 2 | no | 0.778 | rejected: manifold |
| `open_box` | 8 | 12 | 5 | 1 | no | 0.667 | rejected: topology |
| `truss` | 32 | 48 | 24 | 8 | yes | 0.327 | rejected: topology |
| `dangling_index` | 8 | 14 | 6 | 0 | no | — | rejected: malformed |

The fill column is the seventh contract's measurement: the enclosed volume of
the mesh over the volume of its bounding box.

Three distinct failure modes show up, and they are worth keeping apart:

* **Topology.** A torus, a trefoil, a helix and a Klein bottle are closed and
  watertight, but `chi = 0` rather than `2`. They are genus-1 (or, for the
  Klein bottle, a genus-1 tube around a self-intersecting immersion — the
  Klein bottle surface itself has no embedding in R^3 at all). A truss of four
  disjoint boxes has `chi = 8`.
* **Manifoldness.** The Möbius strip has a boundary, and the flap on the cube's
  edge puts three faces on one edge. The flap is the interesting case: its
  Euler characteristic is still `2`, so the topology check alone would pass it.
  The edge-incidence check is what catches it.
* **Malformed input.** A face index that addresses no vertex is rejected up
  front instead of panicking the deformation audit.

## The decisive experiment

A Rattle era is observable only through the image it produces. So the question
is not "can it draw this?" but "can it tell this apart from something else?".

The example casts rays at two structures — a solid block and the same block
with an internal cavity that opens at the top — and compares the depth images
over a 96×96 grid:

```
Front view (+Z), 96x96 samples over the outline:
  samples hitting both meshes : 9216
  samples where they disagree  : 0
  largest depth difference      : 0.000000 mm

Top view (+Y), 96x96 samples over the outline:
  samples hitting both meshes : 9216
  samples where they disagree  : 3364
  largest depth difference      : 420.000000 mm
```

**From the front the two structures are not merely similar; they are
indistinguishable.** Every one of the 9216 sample rays hits both meshes at the
same depth to the last bit. A 2D field has no input that separates them, so no
choice of `d`, no palette, and no amount of proof effort recovers the
difference. The difference only appears once a view line enters the opening.

And here is the part that cuts the other way: **the topology contracts accept
both of them.** They are genus-0, watertight, and within tolerance, so both
pass every topological and dimensional contract. The two systems fail on the
same pair, for different reasons:

| | Solid block | Hollow block |
| --- | --- | --- |
| Rattle (2D field) | representable | **not representable** — same image |
| PAC Rattle (topology) | certified | **certified** — same topology |

The statistic that separates them is the solidity ratio — enclosed volume over
bounding-box volume:

```
  solid_cube           enclosed    125000000.0 mm^3   bbox    125000000.0 mm^3   solidity 1.000
  hollow_open_cube     enclosed     87200000.0 mm^3   bbox    125000000.0 mm^3   solidity 0.698
```

## The seventh contract, and what it costs to calibrate

The seventh deterministic contract measures that ratio and compares it with a
floor carried in the asset specification, `MeasurementSpec::min_volumetric_ratio`.
Under a box-class floor of 0.95 the hollow block is refused and the solid block
is issued a certificate.

The floor has to be **calibrated per asset class**, and the gallery shows why
with hard numbers:

| Structure | Fill | Legitimate? |
| --- | --- | --- |
| `solid_cube` | 1.000 | yes — a box fills its box |
| `non_manifold_edge` | 0.778 | no, but rejected earlier |
| `hollow_open_cube` | 0.698 | **no** — the cheat |
| `open_box` | 0.667 | no, but rejected earlier |
| `uv_sphere` | 0.491 | yes — a sphere fills π/6 of its box |
| `torus` | 0.488 | no, but rejected earlier |
| `reference_humanoid` | 0.470 | yes — a tapered figure |
| `truss` | 0.327 | no, but rejected earlier |
| `klein_bottle` | 0.267 | no, but rejected earlier |
| `mobius_strip` | 0.236 | no, but rejected earlier |
| `trefoil_tube` | 0.134 | no, but rejected earlier |
| `helix_spring` | 0.099 | no, but rejected earlier |

**The hollow block fills more of its box than the legitimate tapered figure or
the legitimate sphere.** No global threshold can separate a hollow cheat from a
legitimate shape: a floor above 0.698 rejects every legitimate non-box shape,
and a floor below it accepts the cheat. That is why the floor belongs to the
*asset specification* — the thing that says what shape this asset is supposed
to be — rather than to the library.

The reference humanoid is certified under a floor of 0.40, which its measured
0.470 clears. The hollow block is refused under a box-class floor of 0.95.

This is the honest limit of the contract: it catches a hollow cheat *against a
specification that states the expected shape*. It does not, and cannot, decide
that a given shape is the right one.

## Where each Rattle era breaks

Mapping the gallery onto the eight eras in `design.md`:

* **Era 2, Antiquity — Platonic wireframe / circle packing.** The invariant is
  an exact Euclidean segment and circle SDF under the triangle inequality
  bound. This is a *projection* of a 3D solid onto the canvas: it can draw the
  edges of a cube, but the cube's solidity is not in the picture. Nothing in
  the wireframe distinguishes the solid block from the hollow one.
* **Era 4, Renaissance — one-point perspective floor.** The contract is
  `z >= Z_MIN > 0`, no division by zero. A structure that crosses behind the
  camera plane violates the precondition outright, and no amount of care in
  the era lets it pass. The same precondition is why deep perspective divides
  were the Q16.16 banding hazard the design already flags.
* **Era 6, Bauhaus — Mondrian BSP grid.** The invariant is that the
  axis-aligned boxes are proved disjoint and area-complete. That is a *planar*
  BSP tree. A 3D lattice of struts needs a 3D BSP tree with a different
  completeness argument, and the truss in the gallery is exactly the case the
  planar proof cannot reach.
* **Era 8, Contemporary — Mandelbrot / Julia escape.** The invariant is
  `||z|| <= 2` before escape, a bound specific to the complex plane. It says
  nothing about a 3D body, and the era has no way to take a cross-section of
  one consistently across the transition combinators.
* **Eras 1, 3, 5, 7 — Neolithic spiral, Girih rosette, Lissajous, Riley
  grating.** All four are planar symmetric or harmonic constructions. The
  Möbius strip is the natural 3D counterpart of the Girih rosette's symmetry
  folding, and it is the one that fails hardest: a non-orientable surface has
  no consistent 2D parameterisation, so even the *drawing* is not faithful,
  never mind the proof.

The three transition combinators make this concrete. `morph_sdf` blends two
fields; `warp_domain` interpolates a coordinate transform; `partition_wipe`
uses a verified geometric mask. All three operate on a 2D field. None of them
can carry a third dimension, so the transitions between eras are well defined
while the *content* is confined to what a 2D field can hold.

## The bobbing case

A structure that moves is a separate axis. The pipeline's deformation audit
now carries two bounds:

```
  natural poses, max strain      : 0.0513  (epsilon 0.08)
  a hard bob, strain              : 0.3000
  deformation audit               : rejected, Deformation peak failure (L-infinity violation):
                                    strain reached 0.3000, exceeding the hard ceiling of 0.1200
  without the peak ceiling         : rejected, empirical failure rate=0.15 exceeds delta=0.05
```

The **L-infinity peak bound** refuses a single pose that exceeds the ceiling,
however rare it is. The **PAC average bound** refuses a failure *rate* over the
sampled poses. The average alone is the weaker of the two: a single hard pose
out of twenty sits exactly at `delta` and would be accepted, which is precisely
the hole that lets a rare tearing pose through.

And a Rattle era cannot pose the question at all — its state is a field, not a
body with joints, so `morph_sdf` interpolates a *picture* rather than a
*movement*. A bobbing 3D structure is outside the model in a way that a static
2D one is not.

## What a 3D extension would need

The natural extension is mechanical rather than conceptual: replace
`Field2D: (x, y) -> d` with `Field3D: (x, y, z) -> d`. The signed distance
to a sphere, a box, a torus and a rounded box are all closed-form and exactly
boundable, so the same style of proof applies. The three transition
combinators generalise unchanged. The costs are real:

* The field evaluation cost grows with dimension, and the verified geometry
  buffer path in the design's WebGPU viewer becomes the primary output rather
  than an optional export.
* The BSP era's disjointness proof becomes a 3D spatial-disjointness proof,
  which is exactly the lemma plumbing the design's own critique says stalls a
  new proof assistant.
* The Q0.16 weight budget bites harder: 65536 levels across three axes is
  fewer distinct values per axis than the current design already budgets for.

The alternative is to keep the design 2D and be explicit that a certificate is
about the *image*, not the object. That is a coherent choice, and it is what
the current design does — but it means the word "verified" attaches to a
picture, and no proof can recover what the picture never contained.
