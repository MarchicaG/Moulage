# The worn garments, looked at one by one (29 December 2026)

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

The 18 golden garments at rest as the program wears them, in the five fabrics at 44 and in calico at
38 and 54 (126 sheets: front, three quarters, left side, back). How to take them again:

```text
MOU_EYE_OUT=<folder> cargo test -p mou-core --release --test eye_sheet -- --ignored --nocapture
```

`MOU_ONLY`, `MOU_SIZE`, `MOU_FABRIC`, `MOU_EASE` choose; `MOU_NEAR=<times>,<up>,<right>` comes near.
Every whole garment comes to rest, no triangles cross, no seam is wider than 0.9 mm. The two halves
`gonna` (every fabric) and `corpetto` (silk) fall off: nothing holds the half that is not there.

## What is wrong, and why

Visible: 3 at first sight, 2 if one looks, 1 from near.

| Garment | Cloth, size | Defect | Vis. | Measure | Cause |
| --- | --- | --- | --- | --- | --- |
| `gonna-ruota` | silk, all; calico 46, 48 | the folds of the left and of the right differ | 3 | twins up to 119 mm apart | order of the solver: **cured** below |
| `abito`, `abito-lungo`, `abito-volant` | jersey, silk, calico | the same | 1–2 | up to 42 mm | the same: **cured**, but in silk (7 to 21 mm left) |
| `gonna-ruota` | silk | a fold as sharp as a knife beside the centre back | 2 | up to 172° | quadratic bending saturates at 180°; five cures closed, below |
| `gonna-volant` | all, most in denim | the waves of the flounce differ left and right | 2 | up to 185 mm | the mesh of the rings and the hinges of the seams: **half cured**, below |
| skirts, trousers, `tuta` | all, 38, 44, 54 | an angular hip | 2–3 | the outline turns by 4 to 12°, the body by 10 to 17° | the body has the angle; the cloth has half of it: below |
| the straight skirts | calico, silk 44, 54 | the cloth sinks under the belly | 2 | 20 to 23 mm behind a ruler | no ease in the file: below |
| trousers, `tuta` | calico | two hollows beside the crotch | 1–2 | 22 to 30 mm, `tuta` 11 to 16 | the surface the pattern is traced on has them: below |
| fitted bodices | silk | the point of the bust at the end of the darts | 2 | not measured | presumably the shape of the body, and the shine |
| sleeveless garments | silk | the armhole is a polygon | 1–2 | chords of 21 mm, 15–25° | the border is drawn by its chords |
| garments with ease in the neckline | all | the neckline goes down | 2 | 13 to 16 mm | the ease: below |

## The neckline goes down by the ease it is given

Not only at 38 and not only `camicetta`: every bodice with 10 mm of ease does it, at every size.
`camicetta` in calico with the ease changed and nothing else, how far the neckline goes down, mm:

| Ease, mm | 0 | 2 | 5 | 10 (the file) | 15 |
| --- | --- | --- | --- | --- | --- |
| 38 | −0.8 | 2.5 | 7.8 | 16.0 | 22.7 |
| 44 | −1.0 | 2.0 | 6.9 | 14.0 | 20.5 |
| 54 | −0.9 | 1.9 | 6.4 | 13.2 | 19.2 |

The ease is put all over, in the neckline too: at 44 it is 425 mm long instead of 376, and a longer
ring rests lower. The solver is right. The cure is in the pattern: the ease held back at the
neckline as it is at the waist (`scene/hang.rs`). To be decided, it changes every bodice with ease.

## The two sides were not solved alike

Every vertex of `gonna-ruota` has a twin at its mirror image in the starting pose, to the bit. After
one step the worst pair was 0.3 to 0.5 mm apart, with the contact of cloth on cloth or without. The
cause was in the colours: the second half of a piece on the fold was coloured round the first, and
2,064 to 2,982 triangles were solved in another order than their images. A wide skirt can fall
into its folds in more than one way, and made of it up to 119 mm.

Now a triangle has the colour of its image; the 71 to 73 pairs on the fold, which share a vertex,
take turns at going first (always the same half first: 36 mm left in silk at 48 instead of 0.4).
Numbers at every size in `mou-core/tests/wheel_twins.rs`, the rule in `mou-sim/src/color.rs`. In
silk at 52 a fold still tips over (17.5 mm, before 13.3).

What it costs, `headless --until-still`, base and new by turns six times, other work on the machine
(load 20 to 45): p95 of the solver 5.69 ms before and 5.60 after on the dress, 4.87 and 4.91 on the
skirt; at rest after 368 steps as before, and 336 instead of 360. The seven garments of `sim_pack_golden` take 9
to 11 colours at 38, 44 and 54.

## The flounce of `gonna-volant`: half cured

The other half is in `volant-onde-note.md`: the two halves of the garment are now kept the image of
each other as it falls, and all 45 rest within 0.1 mm of their mirror image.

Its three rings start as mirror images within a thousandth of a mm, and ended up to 185 mm apart. How
far the worst vertex is from the image of its twin at rest, mm, before and after (30 December):

| | calico | denim | silk | jersey | wool |
| --- | --- | --- | --- | --- | --- |
| 38 | 12 → 1 | 91 → 4 | 48 → 20 | 45 → 0 | 102 → 2 |
| 40 | 27 → 29 | 176 → 175 | 52 → 56 | 76 → 20 | 20 → 1 |
| 42 | 26 → 1 | 166 → 103 | 20 → 22 | 38 → 37 | 46 → 1 |
| 44 | 42 → 0 | 185 → 187 | 67 → 1 | 22 → 10 | 48 → 0 |
| 46 | 11 → 26 | 157 → 1 | 64 → 66 | 64 → 21 | 10 → 20 |
| 48 | 15 → 0 | 43 → 0 | 44 → 4 | 48 → 39 | 16 → 35 |
| 50 | 14 → 35 | 21 → 1 | 22 → 1 | 19 → 40 | 30 → 1 |
| 52 | 23 → 8 | 19 → 1 | 20 → 0 | 11 → 9 | 45 → 15 |
| 54 | 58 → 0 | 33 → 1 | 35 → 1 | 42 → 8 | 33 → 39 |

Within 5 mm: none of the 45 before, 22 after; the median from 38 mm to 8.

Two causes, both in what the solver is given and both cured:

1. **The rings were meshed each on its own**: a quarter of their triangles had no image. Now the ring
   on the middle is meshed by halves and the third is the image of the first (`mou-sim/src/even.rs`).
   Only on a hem: over the garment, at a neckline or a waist, a flounce comes to rest or tangles by
   little, and with even rings two borders of the dress and one of the pleated skirt lost theirs.
2. **The hinge across a seam was on the edge of the first of its two pieces**: the outer ring at one
   joint, the middle one at the other, and always the same back at the centre back. The two joints were
   23 mm apart after 64 steps, now 3. It is two hinges of half the stiffness, one on each edge.
   On every seam of every garment, not the flounce alone.

As packed the garment is now its own mirror image: triangles, links, masses and hinges, held at the
nine sizes by `mou-core/tests/wheel_twins.rs`.

**What is left** grows from the middle: the triangles on the fold cannot be solved at once with their
images, some tenths of a mm in the first step, and a wave that starts right on the centre back (denim)
or on the centre front (calico, jersey) stands on a knife's edge and falls to one side. `abito-volant`, whose
rings do not cross the middle, stays within 14 mm.

Tried, and no cure: the pairs on the fold turning round at every substep (denim the same, and it no longer comes
to rest); the two rings of a joint sewn in the same order on both sides (nothing outside the noise).
Not tried: a joint of the rings on the centre front, which changes the pattern.

## The hips, the belly, the crotch, the sharp fold: measured, nothing to cure in the fall

`MOU_HIP_SIZES=38,44,54 cargo test -p mou-core --release --test hips_worn hollows -- --ignored
--nocapture`; the angle of the hips with `hips` instead.

- **Hips.** Between chords of 100 mm the outline of the body turns by 10°, 15° and 17° at 38, 44 and 54,
  that of the cloth by 10°, 6° and 4° on the straight skirt, 8°, 7° and 12° on the trousers. The cloth
  softens the angle and adds none.
- **Belly.** `gonna-guidata` and `gonna-volant` have no ease. The cloth is 2 mm from the belly and from the
  front of both thighs, and goes straight from one thigh to the other. Under the belly the thighs themselves
  are 24 mm behind a ruler laid from the belly to the knee (28 at 54); the cloth is 20 (22). With 10 mm of
  ease it is 0.7, with 20 it is 0.2. The dress and the wheel skirt, which have cloth to spare, do not do it.
- **Crotch.** Beside the middle, 80 mm under the hips, the working surface has a hollow of 21, 24 and
  30 mm at 38, 44 and 54, and the trousers of 23, 23 and 28: the pattern was traced into it. More
  ease does not take it out (30 mm with 20). It would take a working surface that bridges the hollow, as the
  form does elsewhere: it changes the pattern of every pair of trousers.
- **The sharp fold** is one column of the mesh wide (15 mm), 47 and 62 mm from the centre back, the same on both
  sides; another like it is 19 mm from the side seam (168°). The hinges on both edges of a seam leave
  it as it was (172° and 173°). Closed before this: a bending law in θ/sin θ, a finer mesh, 120 substeps,
  a hem six times as stiff, a zip 170 times. Cured since (`seta-pieghe-note.md`): the torque of the
  quadratic bending falls past a right angle, and a fold that passes it snaps shut.

## Two GPU tests the halves of the fold broke

Colouring the halves of a piece alike (`0cb3b11a`) lost two neckline flounces in `flounce_borders` and
failed `wheel_probe`.

- **The flounces.** What was lost was not a wave through another but the two free ends at the opening of
  the garment, 1 to 3 mm through each other: they started on one line in one plane, neither on a side of the
  other. Whatever changed the last bit moved the losses from one neckline to another (with the old
  colouring `tuta` lost one instead). The ends now start lapped (`mou_sim::flounce`, "Two free ends"):
  83 borders are worn with a flounce, 76 were asked for, and the same 83 with either colouring. Raising one end
  over the other without an overlap was not enough. Still lost, with either: the neckline and the waist of the two
  bodices with sleeves at 54, crossed within the first eight steps, and the ankle of `tuta` at 38 and 44.
- **The wool.** The test asks that a hem in wool close 5% less than in calico, at size 44. It is 0.9504 where it
  was 0.942. At the other sizes it was over 0.95 with the old colouring too: `gonna-ruota` from 48 up,
  `abito` at 38, 40 and from 48 up, to 0.984 at 52. The two fabrics are too near each other (D202); the
  colouring moved the one size that is held. Not cured: it takes another wool or another calico.
