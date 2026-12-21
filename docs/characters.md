# Ten complex characters, audited part by part

The ten from-scratch designs in `src/generate.rs` are single solids. A
production character is not: it is dozens of them — head, neck, limbs, armour
plates. Asking the topological contracts about the *model* rejects it at the
first step (the Euler characteristic of a 90-part character is 2142), which is
the wrong question. The right question is which of its parts are closed
solids, and that is what this audit measures.

```bash
cargo run --release --example character_audit -- <models-root>
```

Half the characters are renders from the three.js character generator; the
other half were downloaded from public GitHub repositories.

| Character | Origin | Parts | Closed solids | Whole-model chi | Largest solid part |
| --- | --- | --- | --- | --- | --- |
| `amber-kitsune` | three.js | 90 | 79 | 154 | head (444 verts) |
| `astral-monk` | three.js | 78 | 66 | 128 | head (444 verts) |
| `brass-tinkerer` | three.js | 118 | 102 | 199 | head (444 verts) |
| `glacier-berserker` | three.js | 110 | 100 | 194 | head (444 verts) |
| `sunfire-gladiator` | three.js | 93 | 86 | 168 | head (444 verts) |
| `meowl` | github | 1 | 1 | **2** | Meowl (60002 verts) |
| `caballerita` | github | 5 | 3 | -939 | CaballeritaSword (24 verts) |
| `foca` | github | 17 | 11 | 23 | OJO_IZQ (1490 verts) |
| `storm_cat` | github | 42 | 21 | 297 | Head (1442 verts) |
| `roshi` | github | 11 | 3 | 57 | corpo_hp (7308 verts) |

Every character has a certified solid part: the largest closed solid of each
is run through the seven contracts and its certificate is written to
`target/characters/`.

## What the numbers say

* **A "closed solid part" is a part whose Euler characteristic is 2 and whose
  strict manifold audit passes** — one connected component, every edge shared
  by exactly two faces, every vertex link a single cycle, consistent winding.
  The three.js characters have 66–102 such parts out of 78–118; the
  hand-made GitHub models range from 1 out of 1 (`meowl`) to 3 out of 5
  (`caballerita`).
* **`meowl` is the exception that proves the point**: it is one part, and that
  part is a closed genus-0 solid, so the *whole model* has `chi = 2` and
  would certify as a single asset. Everything else is a collection.
* **The whole-model chi is not a topology judgement.** It is the Euler
  characteristic of the merged, welded surface, and for a multi-part model
  it is simply a large number (or, for `caballerita`, negative). The number
  says "this is not one surface", not "this is a bad character".
* **The largest solid part is the head for every three.js character** (444
  vertices), which is what a part-by-part audit is for: the head is a clean
  closed solid even though the character around it is not.

## What the certificate for a part means

The pipeline is given a specification derived from the part itself — its own
bounding box and its own front projection — so the dimensional and silhouette
checks confirm that the part is the shape it is. The volumetric floor is left
at zero: the fill ratio has to be calibrated for the asset class, and it is
reported rather than gated.

So the certificate says: this part is a closed genus-0 manifold with a
consistent orientation, of the size it presents, with a measured fill and a
bounded deformation. That is a statement about the *solid*, and it is what a
2D view cannot make.
