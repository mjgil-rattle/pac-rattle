# Surveying a real glTF corpus against the PAC Rattle contracts

The GLB Atlas holds **2,071 `.glb` files** downloaded from 36 public GitHub
repositories: game props, environment kits, chibi characters, creatures,
benchmark scenes. That is a far more demanding corpus than the generated
primitives the pipeline was designed around, so it is worth asking what the
contracts actually say about real assets.

```bash
cargo run --release --example glb_survey -- <directory> [limit]
```

The survey reads every asset with `pac_rattle::gltf`, welds it, merges its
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

## The thing that changes every number: welding

A glTF asset is usually **unwelded**: every triangle carries its own copy of
each corner, so two faces that meet at a vertex do not share a vertex index.
Across the corpus only about a quarter to a third of the vertex references are
distinct positions:

| Asset | vertices | unique positions | ratio |
| --- | --- | --- | --- |
| `amber-kitsune.glb` | 15,738 | 5,292 | 0.336 |
| `field_medkit.glb` | 708 | 188 | 0.266 |
| `arcane_tower.glb` | 7,900 | 2,246 | 0.284 |
| `quad_box.glb` (a fixture) | 8 | 8 | 1.000 |

The topology contracts are statements about the surface, so the indices have
to be welded before they mean anything. Without that step the Euler
characteristic measures the vertex indexing, not the shape: a closed cube
exported unwelded has 24 vertices, 24 edges and 6 faces, so `chi = 6` and it
is not watertight — and it is rejected for a reason that has nothing to do
with the cube.

`Mesh::welded` merges vertices that share a position, and the loader and the
survey both apply it before the contracts are asked. The difference it makes:

| Measure | Unwelded | Welded |
| --- | --- | --- |
| Assets watertight | 25 | **501** |
| Assets genus-0 and watertight | 1 | **162** |
| Assets a single connected component | 51 | **302** |
| Parts watertight | 346 | **6,365** |
| Parts genus-0 | 208 | **4,025** |

An earlier revision of this survey reported the left-hand column and
concluded that the contracts certify one asset in 1,849. That was wrong: it
was measuring the exporter's vertex layout. Welded, the answer is 162 of
1,849 — 8.8% — and they include real characters rather than only fixtures:

```
meowl.glb                  60002 verts  120000 tris  fill 0.359
hand-left-open.glb         10002 verts   20000 tris  fill 0.185
marble-bust.glb             8730 verts   17456 tris  fill 0.296
02_titanium_bolt.glb        1386 verts    2768 tris  fill 0.385
```

## What the contracts still say about the rest

| Measure (welded) | Assets |
| --- | --- |
| Readable | 1,849 |
| Watertight — every edge shared by exactly two faces | 501 |
| Genus-0 and watertight | 162 |
| A single connected component | 302 |
| One primitive per file | 1,164 |
| Average volumetric fill ratio | 0.372 |

Per part, which is the more meaningful unit for a model made of many:

| Measure (welded) | Parts |
| --- | --- |
| Parts in the corpus | 10,206 |
| Watertight on their own | 6,365 (62%) |
| Genus-0 on their own | 4,025 (39%) |

A character model with 90 primitives is still rejected at the first step,
because the *model* is not one closed surface:

```
$ pac-rattle-verify audit amber-kitsune.glb out.pratt
Auditing a model of 90 primitives against a specification derived from itself.
[1/7] Topology audit: V=5292, E=..., F=..., chi=...
Audit failed: Topological violation
```

## What this means for the contracts

The contracts are correct for what they were written for — a generated
character that is a single closed genus-0 solid. Applied to whole production
assets they are mostly not the right question, because production assets are:

* **not one piece** — a character is dozens of parts, so the *model's* `chi`
  is a large number while many of its parts are perfectly good closed solids;
* **not always closed** — some props are open shells;
* **not always genus-0** — a torus, a bent tube or a handle is genus-1, and
  the topology contract rejects it even though it is a perfectly good solid.

Three ways to make the contracts fit the domain, in increasing order of
effort:

1. **Audit the parts, not the model.** 6,365 of the 10,206 parts are
   watertight and 4,025 are genus-0. A per-part audit would certify the solid
   sub-objects of a character without demanding that the whole character be
   one manifold.
2. **Record the genus rather than demanding 2.** The topological contract
   could require a closed surface and *report* its genus, so that a torus is
   certified with `chi = 0` instead of being refused.
3. **Audit for fabrication, not for topology.** For a 3D-printing pipeline the
   questions are different: is the surface closed, is the wall thickness
   above the nozzle diameter, are there self-intersections. That is a
   different contract set, and the volumetric fill ratio is one part of it.

The seventh contract is already in the right shape for this. The fill ratio
is 1.000 for a solid box and 0.372 on average across the corpus — the number
only means anything against a calibrated expectation, which is what
`MeasurementSpec::min_volumetric_ratio` is for, and why the certificate now
carries the floor it was certified against.

## Defects the corpus found in the reader

Running against 1,849 real files found three defects that the hand-written
tests had missed:

* **A transposed nibble in the GLB magic constant** — `0x46544C67` for
  `0x46546C67`, which rejected every file in the corpus.
* **Absent node fields defaulting to zero.** A node with no `scale` was given
  a scale of zero and a node with no `rotation` was given the quaternion
  `(0, 0, 0, 0)` instead of the identity. Both collapsed the model's vertices
  onto a point. The visible symptom was the average fill ratio reading 0.002
  before the fix and 0.372 after it.
* **Unwelded geometry**, described above, which made the topology audit
  measure the exporter's vertex layout rather than the shape.

A fourth observation: some assets report a fill ratio **greater than 1**,
which means their faces are not consistently wound and the signed volumes do
not cancel. The strict orientation check rejects those, and the reader would
have to agree with it about which way is out.
