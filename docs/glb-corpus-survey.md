# Surveying a real glTF corpus against the PAC Rattle contracts

The [GLB Atlas](../) viewer holds **2,071 `.glb` files** downloaded from 36
public GitHub repositories: game props, environment kits, chibi characters,
creatures, benchmark scenes. That is a far more demanding corpus than the
generated primitives the pipeline was designed around, so it is worth asking
what the contracts actually say about real assets.

```bash
cargo run --release --example glb_survey -- <directory> [limit]
```

The survey reads every asset with `pac_rattle::gltf`, merges each model's
primitives into one mesh, and measures it.

## What could be read

| | |
| --- | --- |
| Files scanned | 2,071 |
| Read | 1,849 |
| Not read | 222 |

The 222 are not failures of the reader; they need a codec:

| Reason | Files |
| --- | --- |
| meshopt compression (`EXT_meshopt_compression`) | 119 |
| Draco compression (`KHR_draco_mesh_compression`) | 100 |
| Other | 3 |

Both extensions compress the vertex data itself, so the positions are not in
the file in any form the reader can use. The reader names the extension rather
than failing with a buffer offset, so the reason is actionable.

## What the topology contracts found

| Measure | Assets |
| --- | --- |
| Readable | 1,849 |
| Watertight — every edge shared by exactly two faces | 25 |
| **Genus-0 and watertight** | **1** |
| A single connected component | 51 |
| One primitive per file | 1,164 |
| Average volumetric fill ratio | 0.372 |

Per part, which is the more meaningful unit for a model made of many:

| Measure | Parts |
| --- | --- |
| Parts in the corpus | 10,206 |
| Watertight on their own | 346 (3.4%) |
| Genus-0 on their own | 208 (2.0%) |

**Exactly one asset in 1,849 would be certified outright** — and it is a test
fixture:

```
effigy/tests/fixtures/quad_box.glb (8 verts, 12 tris, fill 1.000)
```

A character model with 90 primitives is rejected at the first step:

```
$ pac-rattle-verify audit amber-kitsune.glb out.pratt
Auditing a model of 90 primitives against a specification derived from itself.
[1/7] Topology audit: V=15738, E=29464, F=15868, chi=2142
Audit failed: Topological violation: euler characteristic chi = 2142 (expected 2)
```

## What this means for the contracts

The contracts are correct for what they were written for — a generated
character that is a single closed genus-0 solid. Applied to production assets
they are almost always wrong, because production assets are:

* **not closed** — most game props are open shells, so they fail the
  manifoldness contract;
* **not one piece** — a character is dozens of parts, so `chi` is a large
  number rather than 2;
* **not genus-0** — a torus, a bent tube or a handle is genus-1, and the
  topology contract rejects it even though it is a perfectly good solid.

Three ways to make the contracts fit the domain, in increasing order of
effort:

1. **Audit the parts, not the model.** 208 of the 10,206 parts are genus-0
   and watertight, and 346 are watertight. A per-part audit would certify the
   solid sub-objects of a character without demanding that the whole
   character be one manifold.
2. **Record the genus rather than demanding 2.** The topological contract
   could require a closed surface and *report* its genus, so that a torus is
   certified with `chi = 0` instead of being refused.
3. **Audit for fabrication, not for topology.** For a 3D-printing pipeline the
   questions are different: is the surface closed, is the wall thickness
   above the nozzle diameter, are there self-intersections. That is a
   different contract set, and the volumetric fill ratio is one part of it.

The seventh contract is already in the right shape for this. The fill ratio
is 1.000 for the one certified asset and 0.372 on average across the corpus
— the number only means anything against a calibrated expectation, which is
what `MeasurementSpec::min_volumetric_ratio` is for.

## Two things the survey caught in the reader

Running against 1,849 real files found two defects that the hand-written
tests had missed:

* **A transposed nibble in the GLB magic constant** — `0x46544C67` for
  `0x46546C67`, which rejected every file in the corpus.
* **Absent node fields defaulting to zero.** A node with no `scale` was given
  a scale of zero and a node with no `rotation` was given the quaternion
  `(0, 0, 0, 0)` instead of the identity. Both collapsed the model's vertices
  onto a point. The visible symptom was the average fill ratio reading 0.002
  before the fix and 0.372 after it.

A third observation: some assets report a fill ratio **greater than 1**, which
means their faces are not consistently wound and the signed volumes do not
cancel. The strict orientation check rejects those, and the reader would have
to agree with it about which way is out.
