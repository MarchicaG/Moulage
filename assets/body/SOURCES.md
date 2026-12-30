# Body assets: sources

`female-v1.moubody` is derived from data files of **MakeHuman**
(<https://github.com/makehumancommunity/makehuman>), which the MakeHuman project released under
**CC0 1.0 Universal** in September 2020. The text of CC0 is in `LICENSE-CC0.txt`.

The CC0 release does not require attribution. We give it anyway: the base mesh "hm08" and its
morph targets are the work of the MakeHuman team (copyright holders at the time of the release:
Data Collection AB, Joel Palmius, Jonas Hauquier; original targets by Manuel Bastioni).

## What is and is not used

- **Used:** data files only, listed below: the base mesh (`base.obj`) and morph targets
  (`.target`). MakeHuman's `LICENSE.md`, section C, places "the base mesh and proxies" and
  "targets and modifiers" under CC0, and each of these files repeats the CC0 statement in its
  header.
- **Not used:** any MakeHuman source code (Python, scripts, shaders), which is AGPL. In particular
  nothing comes from the measurement plugin: the measurement rings of this project are defined by
  our own geometric recipes.

## Pinned sources

- Repository: `makehumancommunity/makehuman`
- Commit: `a8bc2d54ff0ac92e78ff71431b1023eda42bf482` (2024-06-26)
- Paths, sizes and SHA-256 of every file: `sources.lock.json`.

The source files are not in this repository. `node scripts/fetch-makehuman.mjs` downloads them
into `assets/sources/makehuman/` (ignored by git) and checks them against the lock.

| File (under `makehuman/data/`) | Used for |
| --- | --- |
| `3dobjs/base.obj` | Mesh "hm08": vertices, quads, and the joint cubes: all of them to measure the pose, those of shoulders, elbows and wrists to place six landmarks |
| `targets/macrodetails/{african,asian,caucasian}-female-young.target` | Female shape: the base plus one third of each |
| `targets/macrodetails/universal-female-young-averagemuscle-{min,max}weight.target` | Morph axis `Weight` |
| `targets/macrodetails/height/female-young-averagemuscle-averageweight-{min,max}height.target` | Morph axis `Height` |
| `targets/breast/female-young-averagemuscle-averageweight-{min,max}cup-averagefirmness.target` | Morph axis `Cup` |
| `targets/measure/measure-bust-circ-{decr,incr}.target` | `BustCirc` |
| `targets/measure/measure-underbust-circ-{decr,incr}.target` | `UnderbustCirc` |
| `targets/measure/measure-waist-circ-{decr,incr}.target` | `WaistCirc` |
| `targets/measure/measure-hips-circ-{decr,incr}.target` | `HipsCirc` |
| `targets/measure/measure-shoulder-dist-{decr,incr}.target` | `ShoulderDist` |
| `targets/measure/measure-neck-height-{decr,incr}.target` | `NeckHeight` |
| `targets/measure/measure-napetowaist-dist-{decr,incr}.target` | `NapeToWaist` |
| `targets/measure/measure-waisttohip-dist-{decr,incr}.target` | `WaistToHip` |
| `targets/measure/measure-upperarm-length-{decr,incr}.target` | `UpperArmLength` |
| `targets/measure/measure-lowerarm-length-{decr,incr}.target` | `LowerArmLength` |
| `targets/measure/measure-upperleg-height-{decr,incr}.target` | `UpperLegHeight` |
| `targets/measure/measure-lowerleg-height-{decr,incr}.target` | `LowerLegHeight` |

`LICENSE.md` of the repository root is downloaded too, as the record of the licence.

## Transformations

Done by `crates/mou-mesh/examples/build_body.rs`, deterministically (same inputs, same bytes):

1. **Female shape.** Every vertex of `base.obj` is moved by one third of the sum of its
   displacements in the three `*-female-young` targets.
2. **Body only.** Vertices 0 to 13379 and the 13378 quads made of them are kept. The rest of
   `base.obj` (tongue, joint cubes, eyes, eyelashes, teeth, genital helper, tights, skirt, hair) is
   dropped. No vertex is added, removed, merged or renumbered: vertex `i` of the asset is vertex
   `i` of `base.obj`.
3. **Units and frame.** Decimetres become millimetres (×100). The body is moved along Y so that
   its lowest point is at `y = 0`. X and Z are unchanged: Y up, +Z in front of the body, +X on the
   body's left, the plane of symmetry at `x = 0`. Positions are rounded to `f32` once, after
   these steps.
4. **Triangles.** Every quad is split along its shorter diagonal, measured on the result of
   step 3 (if the two are equal, along the one that starts from the vertex with the smallest
   index; this never happens on this mesh). Quad `q` becomes triangles `2q` and `2q + 1`.
5. **Morph targets.** Each of the 30 target files is restricted to vertices 0 to 13379, scaled
   to millimetres, and stored as displacements in `f32`; entries that move nothing are dropped.
   Targets are paired by axis: `decr`/`min` for negative weights, `incr`/`max` for positive ones.
   Each target is then made its own mirror image through `x = 0`, bit for bit, so that every
   body made from the asset is as symmetric as the base mesh: the `x` of the displacement of a
   vertex of the plane of symmetry becomes zero, and two mirror vertices whose displacements
   are not mirror images take the mean of one and the image of the other. On these sources
   this changes 13 numbers: `measure-hips-circ-incr.target` moves thirteen vertices of the
   middle line sideways by 0.001 dm (its last decimal), eight on the centre front from the
   lower belly to the crotch and five on the centre back; every other target is already
   symmetric. The tool prints what it repaired and writes it in the report.
6. **References.** Landmarks, reference lines and the definitions of the eight measurements are
   computed on the result of steps 1 to 4 by our own geometric recipes
   (`crates/mou-mesh/src/body/recipes.rs`, where each one is described) and stored as points fixed
   on the triangles. Their input is the surface and, for the shoulder points, the elbows and the
   wrists, the centres of six joint cubes of `base.obj` (`joint-{l,r}-{shoulder,elbow,hand}`, moved
   with the female shape like every other vertex). No ring, vertex list or measurement of
   MakeHuman is used.
7. **Zones.** Every triangle is marked as head, hand, foot, arm or none by our own recipes
   (`crates/mou-mesh/src/body/zones.rs`), from the references of step 6 and from the height of
   the centre of one more joint cube of `base.obj` (`joint-l-ankle`). No vertex group or
   material of MakeHuman is used.

Rebuild and compare:

```
node scripts/fetch-makehuman.mjs
cargo run -p mou-mesh --example build_body -- --sources assets/sources/makehuman \
    --out assets/body/female-v1.moubody --report target/mou-body/report.json \
    --scene target/mou-body/neutral.bin --zones target/mou-body/zones.bin
cargo test -p mou-mesh --test body_asset
```

The test `rebuilding_from_the_sources_gives_the_versioned_asset` fails if the rebuilt bytes differ
from the versioned file. The file format is described in `crates/mou-mesh/src/body/format.rs`.

## The mesh, as measured

13380 vertices, 26756 triangles (13378 quads, no other polygon); one closed oriented surface of
genus 0, no boundary; exactly mirror-symmetric, with 188 vertices on the plane of symmetry.
Stature 1589.8 mm. A-pose: arms 45.9° from the vertical, elbows bent 38.7° with the forearms
pointing 39.6° forward. Smallest triangle height 0.20 mm, no degenerate triangle.

Measured with the references of step 6, mm: bust 841, underbust 704, waist 652, hips 904 (taut
tape), shoulder width 405, arm 461, rise 292: close to an Italian size 40.
