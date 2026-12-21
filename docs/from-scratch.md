# Ten assets generated from scratch

`docs/scope.md` argues that PAC Rattle's strength is the *contract plus
generator* pair. This is that pair, ten times over: ten procedural designs in
`src/generate.rs`, each written against the specification it is certified
against.

```bash
cargo run --release --example from_scratch
```

Nothing is read from disk. Each design is a handful of numbers — a profile, a
radius, a height — that builds its rings and declares the size range, the fill
floor and the front outline it must present.

| Design | V | E | F | chi | fill | Verdict |
| --- | --- | --- | --- | --- | --- | --- |
| `sphere` | 289 | 576 | 289 | 2 | 0.509 | CERTIFIED |
| `capsule` | 221 | 440 | 221 | 2 | 0.683 | CERTIFIED |
| `barrel` | 120 | 216 | 98 | 2 | 0.634 | CERTIFIED |
| `vase` | 192 | 360 | 170 | 2 | 0.446 | CERTIFIED |
| `teardrop` | 241 | 480 | 241 | 2 | 0.425 | CERTIFIED |
| `hex_prism` | 12 | 18 | 8 | 2 | 0.750 | CERTIFIED |
| `obelisk` | 12 | 20 | 10 | 2 | 0.592 | CERTIFIED |
| `pyramid` | 5 | 8 | 5 | 2 | 0.333 | CERTIFIED |
| `star_badge` | 20 | 30 | 12 | 2 | 0.370 | CERTIFIED |
| `gem` | 10 | 24 | 16 | 2 | 0.236 | CERTIFIED |

Ten certified, zero rejected. The certificates are written to
`target/from-scratch/*.pratt`.

## How a design is built

Everything is a stack of rings. A ring is a closed loop of `(x, z)` points at
a height `y`; a ring with a single point is a pole. Stacking rings bottom to
top is enough for every shape here:

* **lathe** — a profile of `(radius, y)` revolved around the vertical axis.
  A sphere is a half circle lathed, a capsule is a cylinder with hemispherical
  ends, a vase is a profile with a neck, a gem is a bicone over an octagonal
  girdle.
* **extrusion** — two rings of the same polygon, joined by quads. A hexagonal
  prism and a five-pointed star badge are exactly that.
* **taper** — rings whose polygon shrinks. An obelisk is a square shaft that
  narrows; a pyramid collapses to a point.

`loft` turns any ring stack into a closed surface: side quads run
`[lower_k, upper_k, upper_k+1, lower_k+1]`, the bottom cap keeps the ring's
order and the top cap reverses it, and a pole becomes a fan. The winding is
the one that faces outward, which is what the strict orientation check wants.

## What each design declares

A design is not just geometry; it carries the specification the audit is run
against.

* **Size** — `span()` reads the envelope off the design's own rings, so the
  measurement audit checks that lofting produced the shape the design asked
  for.
* **Fill floor** — a per-design `min_fill`, because the fill ratio is a
  property of the shape: a pyramid fills 0.333 of its box and a capsule 0.683,
  so a single global floor would mean nothing.
* **Outline** — the silhouette is derived from the same rings, projected
  through the same front camera the audit uses. The front view looks along
  `-Z`, so screen x is the negated world x; taking the extremes in world
  coordinates is wrong for any shape that is not symmetric about the vertical
  axis — which is exactly what the star badge caught when it was first run
  (projection error 57.3, because its leftmost point is an inner point at
  `-242.7`, not the outer `-300`).

## Why this is the interesting shape for the crate

A generator written against the contracts is a different thing from a
generator that happens to pass them:

* every design is genus-0, watertight, one connected component, one face per
  edge and consistently wound — because that is what the contracts demand, not
  because a validator was bolted on afterwards;
* the same numbers that build the mesh also declare its spec, so a change to
  the generator changes the specification it is held to;
* each certificate carries the geometry's SHA-256 and the claims, so a change
  to a design is visible in the diff of its `.pratt` file.

That is the loop `docs/scope.md` describes: propose, certify or reject, and
read the contract that broke.
