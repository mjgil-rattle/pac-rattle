# What Bob cannot do, that PAC Rattle can

[Bob](https://github.com/Bndrwe/bob) is a 3D modelling, lighting and path
tracing engine for AI agents, written in Anthropic's Rattle. Its README is
explicit about what it checks and about what it does not do, which makes it a
useful yardstick: this is the other side of that ledger.

```bash
cargo run --release --example bob_gaps
```

Each gap is run, not asserted: the demonstrations call the same functions the
pipeline calls.

## What Bob checks

From its README, per part: **watertightness**, **non-manifold and boundary
edges**, **shell count**, **genus**, **volume**, **area** and **bounding box**,
where a leak or a stray piece is, and whether **two parts almost touch without
being joined**. Its language (`bob spec`) exposes the modeler, and
`bazel build //:bob_proved` proves the whole program safe.

## What Bob does not do

| # | Gap | Bob's documented behaviour | What PAC Rattle does |
| --- | --- | --- | --- |
| 1 | `glb_import` | "OBJ and STL meshes load ... GLB/3MF/STEP import is not implemented yet" | imports a glTF binary (parts, welded) and audits it |
| 2 | `dimension_window` | reports `bbox=[...]`; no tolerance contract | `MeasurementSpec` intervals reject a 1%-oversize part |
| 3 | `silhouette_reference` | no projection at all | compares the front outline with the declared one |
| 4 | `cross_view_consistency` | no multi-view bound | Azuma–McDiarmid bound over K sampled views |
| 5 | `pose_deformability` | static checks per part | samples natural poses, bounds the failure rate |
| 6 | `peak_strain` | no strain contract | L∞ ceiling refuses a single hard pose |
| 7 | `conformal_aesthetic` | no statistical contract | conformal lower bound ≥ 0.70 |
| 8 | `bradley_terry_preference` | no preference model | win probability with its Hoeffding margin |
| 9 | `volumetric_fill_floor` | reports `vol`; no floor | rejects a hollow block at a box-class floor |
| 10 | `signed_certificate` | prints JSON per run; signs nothing | content-addressed, signed `.pratt` certificate |

The ten demonstrations, run:

```
 1. glb_import                 -> imported 1 part(s), 8 vertices
 2. dimension_window           -> 404mm part rejected: Height deviation
 3. silhouette_reference       -> declared outline error 0.0000;
                                   world-space outline rejected
 4. cross_view_consistency     -> own outline error 0.0000; foreign outline rejected
 5. pose_deformability         -> 20 natural poses, max strain 0.0513
 6. peak_strain                -> strain 0.30: average accepts 1/20, ceiling refuses
 7. conformal_aesthetic        -> score 0.865 -> conformal [0.74, 0.99]
 8. bradley_terry_preference   -> 420-180 tournament -> win prob 0.70 +/- 0.06
 9. volumetric_fill_floor      -> solid fills 1.000 (passes); hollow 0.698 (rejected)
10. signed_certificate         -> SHA256_562c624f8a69..., tampering detected
```

Ten of ten demonstrated.

## The interesting ones

**The two ways round.** Bob has checks PAC Rattle does not: it measures
**genus** (a mug with a handle reports `g=1` and is fine) and **shell count**,
and it has a **"parts that almost touch"** warning that catches a handle
floating 5.5 mm from a mug. The contracts here demand `chi = 2` — a torus is
rejected outright — and have no notion of two parts almost meeting. So the two
are complementary: Bob's checks are about **building a solid correctly**,
PAC Rattle's are about **meeting a declared specification**.

**What a specification buys.** Gaps 2–9 are all the same shape: Bob *reports*
a number (bbox, volume, area, genus), PAC Rattle *holds the asset to a
declared bound*. A bounding box is not a tolerance; a volume is not a fill
floor; a genus is not a topology requirement. That is why the certificate
carries the floor it was certified against.

**Statistical contracts have no analogue at all.** Bob has nothing like the
conformal aesthetic interval, the Bradley–Terry preference probability, or the
Azuma–McDiarmid and Hoeffding bounds. Those are the PAC half of the name, and
they are the part of this crate that has no counterpart in a deterministic
modeler.

**Import is a one-way door today.** Bob exports GLB, STL and OBJ, but cannot
read GLB — so there is no way to bring an existing asset into Bob to check it.
The import layer here reads 1,849 of the 2,071 `.glb` files in the GLB Atlas
corpus (see [`glb-corpus-survey.md`](glb-corpus-survey.md)).

**A part-level check is not a certificate.** Bob's checks come back as a line
of text per part in the run that built it. A `.pratt` certificate is a
separate artifact: it names the geometry by its SHA-256, carries the claims,
and is signed — so it can travel with the asset and be verified later by
someone who did not run the build.
