# Ten minimal solids: what a 2D field cannot do, that the contracts can

A 2D field (`Era_k : (u, v) -> (d, palette_t)` in the design document) renders
the outline a solid casts. It cannot see the faces behind the outline, the
volume they enclose, or whether the surface is closed at all — a flat cut-out
of the same outline looks identical to it.

`src/minimal.rs` holds the ten smallest closed genus-0 polyhedra there are,
in ascending vertex order, each certified by the seven contracts:

| Solid | V | F | chi | Volume (mm³) | Fill | Outline points |
| --- | --- | --- | --- | --- | --- | --- |
| `tetrahedron` | 4 | 4 | 2 | 13,101,333 | 0.333 | 4 |
| `square_pyramid` | 5 | 5 | 2 | 16,000,000 | 0.333 | 5 |
| `triangular_bipyramid` | 5 | 6 | 2 | 10,059,751 | 0.167 | 5 |
| `octahedron` | 6 | 8 | 2 | 10,666,667 | 0.333 | 6 |
| `triangular_prism` | 6 | 5 | 2 | 20,784,610 | 0.500 | 6 |
| `pentagonal_pyramid` | 6 | 6 | 2 | 9,510,565 | 0.230 | 6 |
| `pentagonal_bipyramid` | 7 | 10 | 2 | 16,484,980 | 0.230 | 7 |
| `hexagonal_pyramid` | 7 | 7 | 2 | 10,392,305 | 0.250 | 7 |
| `cube` | 8 | 6 | 2 | 64,000,000 | 1.000 | 8 |
| `square_antiprism` | 8 | 10 | 2 | 17,066,667 | 0.333 | 8 |

```bash
cargo run --release --example minimal_solids
```

Ten of ten certified; the certificates go to `target/minimal/`.

## As simple as possible

The vertex counts are the point: **4, 5, 5, 6, 6, 6, 7, 7, 8, 8**. There is no
closed genus-0 polyhedron with fewer than four vertices, and these ten are the
smallest at each count:

* **4** — the tetrahedron, the smallest closed surface there is.
* **5** — a square pyramid and a triangular bipyramid (a triangle with an apex
  on each side).
* **6** — octahedron, triangular prism, pentagonal pyramid.
* **7** — pentagonal bipyramid, hexagonal pyramid.
* **8** — the cube and the square antiprism (two rotated squares joined by
  triangles).

## What the 2D view loses

The outline column is the whole of what a 2D field can see: the boundary
points of the front projection.

| The 2D field sees | The contracts see |
| --- | --- |
| an outline of 4–8 points | 4–10 faces, `chi = 2`, 4–8 vertices |
| a flat picture | the enclosed volume, 9.5M–64M mm³ |
| nothing of the back | every edge shared by exactly two faces, every vertex link one cycle |
| no notion of "inside" | the fill ratio: 0.167 (triangular bipyramid) to 1.000 (cube) |

A tetrahedron's front projection is a triangle. A 2D field cannot tell that
triangle from a flat cut-out of a triangle; the seven contracts certify the
four faces, the six edges and the 13.1M mm³ the tetrahedron encloses.

## How they are built

Each solid lists its vertices and its polygon faces explicitly; a small
helper orients every face away from the centroid so the winding is outward,
which is what the strict orientation check wants. The tests pin the vertex
counts, the genus, the manifoldness and the positive enclosed volume.
