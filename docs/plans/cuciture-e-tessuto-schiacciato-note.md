# Seams a later link opened, and cloth crushed instead of folding (31 December 2026)

The worn reference garments looked at as a dressmaker would: the shirt, the shirt dress, the long
dress, the jumpsuit, the trousers with a fly, the skirt and the trousers on an elastic, the dress
with flounces and the wheel skirt, from the front, the side and the back, in silk, denim and wool
at 38, 44 and 54 (81 falls, all at rest, none through itself). What was found, what was cured
(the seams, and the crushed cloth), and what is left.

## How it is measured

`crates/mou-core/tests/eye_sheet.rs` photographs a garment at rest and prints a line of numbers.
Two are new (`tests/common/worn_rest.rs`):

- **crushed cloth**: per triangle, the smaller principal stretch of the map from the paper to the
  garment worn (the square root of the smaller eigenvalue of `FᵀF`); 1 is its width on the paper.
  The line gives the paper of the triangles narrower than 0.9, in cm², what they keep of their
  width, and the heights they are between;
- **the widest seam**, with the place where it is.

```text
MOU_EYE_OUT=<folder> MOU_ONLY=gonna-ruota,camicia MOU_SIZE=38,44,54 MOU_FABRIC=jeans,lana \
    MOU_LOOKS=grey CARGO_INCREMENTAL=0 cargo test -j 4 -p mou-core --release --features gpu \
    --test eye_sheet -- --ignored --nocapture
```

`MOU_LOOKS=none` prints the numbers alone. The list of `eye_sheet` now has `camicia`,
`gonna-elastico` and `pantaloni-elastico` (21 garments).

## What a dressmaker would call wrong

Visible: 3 at first sight, 2 if one looks, 1 from near or only in the numbers.

| | Defect | Vis. | Measure, before | Cause | |
| --- | --- | --- | --- | --- | --- |
| 1 | A waist on an elastic has no gathers under it: the skirt and the trousers hang as if darted, slim | 3 | 2,293 to 3,113 cm² of the skirt narrower than 0.9 in denim and wool, down to the hem (of 7,937 at 44) | the cloth is crushed in its plane | **cured**, but in silk and under a flounce |
| 2 | Denim and wool on a wide skirt hang as a smooth cone, no folds at the hem | 3 | wheel skirt at 44: 1,112 cm² crushed in denim, 1,546 in wool, 175 in silk | the same | the same |
| 3 | Wool and calico alike | 2 | their hems 4.96% apart on the wheel skirt | the same, hidden under a preset | the same |
| 4 | The seam of a sleeve opens where the sleeve is gathered into the cuff, and the seams under an elastic | 1 | shirt at 54: 0.86 mm in silk, 0.72 in calico; elastic trousers at 38 in silk 0.55 | the order the links are solved in | **cured** |
| 5 | The side seams of the dresses open across the waist at 38 | 1 | 0.61 to 0.68 mm; with flounces 0.83 to 0.92, over the 0.7 allowed | the same | **cured** |
| 6 | The waves of a flounce on a hem are of unequal size | 2 | gaps from 0.28 to 2.04 of the mean (`volant-onde-note.md`) | | not touched |
| 7 | Folds of silk still angular | 1–2 | sharpest hinge 118° on the wheel, 127° on the dress | one column of the lattice (`seta-pieghe-note.md`) | not touched |
| 8 | The armhole of a sleeveless garment is a polygon | 1–2 | chords of 21 mm (`occhio-note.md`) | the border is drawn by its chords | not touched |

The collar and the cuffs, drawn and not simulated, showed nothing at the three sizes from the three
sides. The tip of the hem at the sides of a lengthened bodice was not measured here.

## 4, 5: a pair was closed, and then a later link moved one of its ends

The links are solved colour after colour, once per substep (block Gauss–Seidel). Along a seam every
vertex has one pair and the order does not matter. Where a seam ends on something else a vertex
has more than one link, and only what is solved last is left closed:

- **On a gathered border** a point of the garment is two vertices with three links: the pair, and
  the cord of each towards its own piece. Pairs are coloured first: the pair is closed, then each
  cord pulls its end back along the border, away from the other. The gap is along the border and is
  what the cords had to take in.
- **Where the side seams meet the seam of the waist** four vertices are one point, held by four
  pairs in a ring: bodice front to bodice back and skirt front to skirt back in the first colour,
  bodice to skirt on the front and on the back in the second. After the first colour the bodice is
  at `P` and the skirt at `Q`; the second brings the front to `P + f·(Q − P)` and the back to
  `P + b·(Q − P)`, where `f` and `b` are the shares of the weights of the two vertices of each
  pair. The corners of four different pieces do not weigh the same, `f ≠ b`, and the pairs of the
  first colour are left open by `|f − b|·|Q − P|`: across the waist, where at 38 the dress is
  tight and the cloth pulls bodice and skirt apart the most (0.65 mm; 0.2 at 44 and 54). Where a
  dart ends on the waist three vertices are held by three pairs, the same (0.28 mm).

**The cure** (`mou_sim::pack`, `opened_again`): every pair that a link solved after it has at one
end is solved once more, in one colour after all the others, as the seam a flounce hangs in
already was (`seam_again`, which stays as it is and comes last). Going through the links from the
last to the first, a vertex already met is one a later colour has: no new buffer in the
workspace. On a ring every half sweep leaves a part of the error (here `|f − b|` of it, now on
the pairs of the second colour); the links solved last leave none. One dispatch more per substep,
of a few dozen links; a garment where no pair has a later link gets nothing, to the byte. No
pattern, no file.

The widest seam of a garment, mm, the worst of silk, denim and wool at 38, 44 and 54:

| | before | after |
| --- | --- | --- |
| `camicia` | 0.86 | 0.16 |
| `abito-volant` | 0.92 | 0.43 |
| `abito-chemisier` | 0.68 | 0.15 |
| `pantaloni-elastico` | 0.55 | 0.09 |
| `abito-lungo` | 0.41 | 0.20 |
| `gonna-elastico` | 0.38 | 0.08 |
| `tuta` | 0.24 | 0.14 |
| `gonna-ruota` | 0.10 | 0.10 |
| `pantaloni-patta` | 0.10 | 0.13 |

Over the 99 falls measured before, the mean of the widest seam goes from 0.24 to 0.10 mm and none
is wider by more than 0.05. The 21 golden garments in silk, denim, wool and calico at 38, 44 and
54: the 237 that can be worn come to rest in as many steps as before (328 on average, 330
before), none through itself (`gonna` in every fabric and `corpetto` in silk slide off the body,
as before); the widest seam of all is 0.43 mm, on `abito-volant` at 38 where the flounce hangs in
the side seam at the waist and five vertices are one point, and no other garment has one over
0.21. `crates/mou-core/tests/opened_seams.rs` holds the shirt at 54, the skirt and the trousers on
an elastic at 38 and the dress at 38 under 0.4 mm, and the dress with flounces at 38 under 0.6.

The elastic trousers in silk at 38 now rest 0.87 mm from the skin at the nearest, as in the other
three fabrics (0.76 to 0.85); they were at 1.70.

The step, `headless --until-still`: the median of the solve in a frame of two steps, ms, the
binary of before and the one of after run in turn four times each (the machine is shared; the
budget is 8):

| | before | after | p95 before | p95 after |
| --- | --- | --- | --- | --- |
| the dress | 4.08 to 4.12 | 4.18 to 4.21 | 5.39 to 5.57 | 5.60 to 5.96 |
| the dress with a flounce (`--flounce`) | 5.07 to 5.08 | 5.14 to 5.15 | 6.20 to 6.31 | 6.28 to 6.37 |
| the skirt on its elastic (`--elastic`) | 3.49 to 3.53 | 3.54 to 3.58 | 4.28 to 4.92 | 4.68 to 5.08 |
| the wheel skirt (`--skirt`: no pair opened, the same bytes) | 3.44 to 3.47 | 3.44 to 3.66 | 4.40 to 4.71 | 4.42 to 4.84 |

The colour more costs about 0.04 ms a step, 2%. The dress comes to rest in the same 368
steps, the skirt on its elastic in 280 (264).

## 1, 2, 3: a thread pushed shorter gave way whatever the bending

D79 made a thread a thousand times softer pushed than pulled, so that a gathered border could come
to the length of its cord: cloth does not resist being pushed, it buckles, in waves the lattice of
15 mm cannot show. But what cloth opposes to being pushed is its bending, and the soft thread knew
nothing of it.

A sheet of bending stiffness `B` pushed in its plane buckles in waves of length `λ` under the load
of Euler, `N = 4π²·B/λ²` per unit of width, and the load does not grow as it is pushed further: the
waves get deeper (their energy is `N·ε` per unit of area at a strain `ε`). The soft thread pushes
back with `0.001·k·ε`. For waves of 75 mm, five steps of the lattice:

| | `N`, g/s² | `0.001·k` (weft), g/s² | crushed rather than folded up to |
| --- | --- | --- | --- |
| denim | 1,123 | 2,000 | 56% |
| jersey | 21 | 50 | 42% |
| wool (at 2.3e4) | 161 | 600 | 27% |
| calico | 112 | 1,000 | 11% |
| silk | 18 | 500 | 3.5% |

So denim was crushed to half its width before a wave of 75 mm cost less, and of 200 mm before 8%.
The stiffer the cloth, the more it was crushed and the less it folded: the opposite of cloth. Silk
folded; the fabrics that should stand out in large folds hung smooth and narrow, and a gather of
1.4 was swallowed whole.

**The cure** (`mou_sim::cpu::crushed`, `shaders/strain.wgsl`): a thread pushed shorter is solved
with the compliance that makes it push back with `N` for `λ` = 75 mm, where that is stiffer than
the soft one of D79, and never stiffer than pulled. In XPBD a force `N` whatever the strain `C` is
the compliance `α̃_bend·C·λ²/4π²`, since `α̃_bend/α̃_thread = k/B`: no new uniform, no new buffer, a
few operations in the pass of the strain, nothing changed with the soft compression off.

**Why 75 mm.** A wave of four steps is a crest, a trough and two nodes: the lattice draws it as a
saw, and buckles in it under `2·B/h²`, the load of Euler for 67 mm. With the load for 75 mm the
cloth is crushed before it is sawn and folds in every longer wave before it is crushed. Tried and
dropped: 60 mm (more is cured, but silk laid back on itself on a table kept a loop that rolls,
`cpu_fold`), 90 and 120 mm (half and a quarter of the cure); the load only while the thread is
crushed by less than a tenth or a twentieth (two states, and half the cure).

### The four tests that failed with the load alone

Each was taken on its own: does it guard something a dressmaker would see?

| test | what happened | what it guards | what was done |
| --- | --- | --- | --- |
| `wheel_twins` | the wheel skirt in silk fell to one side at 48, 50 and 54 (8.6, 50.8, 22.2 mm; before, 52 alone tipped) | a skirt that is its own mirror image hangs as one: seen | **silk is left to the soft thread** |
| `flounce_borders` (2) | on the trousers and the guided skirt 5 flounces worn where 6 were | a flounce asked for is worn: seen | **a garment with a flounce is left to the soft thread** |
| `flounce_rest` (2) | the flounce in the side seams of the dress ends through the cloth and is taken off, at 54 | the same | the same |
| `cuff_pixels::the_hand_is_free` | the cuff hides 5,864 pixels of the hand from behind at 54, of 22,354 beyond the line: more than the quarter allowed (5,273 of 22,790 before) | the cuff ends where the sleeve was drawn: it does | **the number**: a third from behind |

- **Silk** (`cpu::folds`, `BUCKLE_LEAST`). The load is asked of a fabric only if its softer thread
  would be crushed by a twentieth before the load is reached: a twentieth of a step of the lattice
  is 0.75 mm, and less shows nowhere. Silk, 3.5%, gained nothing from the load (175 cm² crushed on
  the wheel skirt, 157 with it) and lost three things: the skirt tipped at three sizes where one
  did, its loop on a table rolled, and its Cusick fell under the published georgette. It is now
  solved as before, to the bit; its bending stays 2.5e3. The sign of `compression` in the
  uniforms says so: no new field.
- **The flounce** (`Settings::buckle`). A garment with a flounce is solved with the soft thread
  alone, as before to the bit but for the bending of wool. Two narrower ways were tried first.
  With the triangles of the flounce alone on the old law the flounces of the borders were worn
  again, but the one in the side seams of the dress at 54 still came to rest through the cloth:
  it is the dress beside it that folds deeper, and the contact lets the fin through. With the
  load coming in as the garment grows from its pose (times the square of the ramp of D63), all
  the flounces of the two tests were worn but one, at 50; and the shirt, crushed while it grew,
  snapped out as the load came in: in denim at 44 and in wool at 38 it came to rest with one
  front standing 130 mm off the body. Dropped. **This is the wart that is left**: a skirt in
  denim stands out as a bell, and with a flounce on its hem hangs as it did.
- **The cuff.** The pictures before and after show the cuff where it was, from the front and from
  behind; the sleeve above it is no longer crushed flat and the cuff hangs rounder, which from
  behind is 600 pixels more of the wrist at nine times the size. The test asked for a quarter of
  what a cuff beyond the line hides and now asks for two sevenths (the worst is 26.2%); from the
  front a tenth, as before.

### Wool retuned

Wool has soft threads and bends less easily than calico: it was the most crushed of the five. D202
and D206 gave it a bending a third above the published range, 2.7e4, so that its hem stood between
calico and silk. Not crushed, with 2.7e4 it falls as calico does (Cusick 45.9% against 48.6).
**Wool: `bend` 2.7e4 to 2.3e4** (0.23 gf·cm²/cm, a sixth above the range instead of a third).
Silk is as it was.

### Before and after

Paper narrower than 0.9 of its width, cm² (silk is as it was, to the bit):

| | denim 38 | denim 44 | denim 54 | wool 44 | calico 44 |
| --- | --- | --- | --- | --- | --- |
| `gonna-ruota` | 1,169 → 190 | 1,112 → 107 | 1,354 → 143 | 1,546 → 502 | 455 → 355 |
| `gonna-elastico` | 2,307 → 606 | 2,292 → 746 | 2,581 → 896 | 2,965 → 1,440 | 1,714 → 1,417 |
| `pantaloni-elastico` | 1,354 → 579 | 1,478 → 710 | 1,824 → 891 | 1,387 → 1,077 | 1,149 → 1,071 |
| `camicia` | 1,886 → 477 | 2,029 → 504 | 2,214 → 515 | 2,193 → 1,004 | 940 → 810 |
| `abito-chemisier` | 1,162 → 17 | 1,165 → 30 | 1,165 → 56 | 1,509 → 398 | 383 → 209 |
| `abito-lungo` | 1,588 → 201 | 1,560 → 206 | 1,650 → 254 | 1,782 → 583 | 689 → 522 |
| `tuta` | 170 → 32 | 97 → 15 | 44 → 20 | 252 → 87 | 26 → 19 |
| `abito-volant` (a flounce: the soft thread) | 1,676 | 1,862 | 1,745 | 1,983 → 1,790 | 550 |

Over the 21 golden garments at 38, 44 and 54: in denim 50,956 → 18,717 cm², in wool 59,779 →
31,472, in calico 28,179 → 24,409; no garment has more than it had. What is left crushed on the
garments with an elastic is the gather itself, in the first 150 to 200 mm under the waist: folds
finer than the lattice. Below it the cloth has its width: the skirt in denim stands out from its
band as a bell, and wool falls from it in folds.

The 21 garments in silk, denim, wool and calico at 38, 44 and 54: the 237 that can be worn come
to rest, in 303 steps on average (312) and 536 at the most (536); none through itself; the widest
seam is 0.43 mm, as it was, and no seam is wider by more than 0.11. How far a garment is from its
own mirror image changes by more than 5 mm in seven falls of 237: three further (`gonna-ruota` in
wool at 38, 9.8 mm from 0.3; `camicia` in calico at 38, 6.1; `abito-volant` in wool at 44, 20.1,
by the bending of wool alone) and four nearer.

**Jersey** (not among the four fabrics above), the 21 garments at 38, 44, 48 and 54, with the
soft thread alone and with the load: it was the most crushed of the five and gains the most,
133,520 → 69,306 cm² over the 80 falls that can be worn (the wheel skirt at 44 2,398 → 1,160, the
long dress 3,479 → 922); all at rest, in 327 steps on average (339), none through itself, the
widest seam 0.45 mm in both. So jersey keeps the load. Two falls end further from their mirror
image, the shirt at 48 (11.0 mm from 0.6, at the armhole) and the bodice with long sleeves at 44
(9.3 from 0.1), and one nearer (the blouse at 38, 0.2 from 6.7).

**The wheel skirt on both sides** (`wheel_twins`, now in denim and wool too): denim hangs even at
the nine sizes, 0.9 mm at the most; wool at seven, 0.6 at the most, and tips one fold to one side
at 38 (9.8 mm) and at 42 (22.2). The test prints the two and holds them under 25. On the base
wool hung even there, 0.3 and 0.6 mm (2.1 at the most, at 48); with its new bending and without
the load it does too, 1.0 at the most: it is the load that tips it, not the bending. A stiffer cloth
under push tips a fold sooner: what the pass of the mirror takes out of a garment with a flounce
(`mou_sim::mirror`) would take out here, for every garment that starts as its own image.

**The shirt in calico rests later**: 352 and 384 steps where it took 248 and 272. Still within
its time, and the other garments in as many steps as before on average; not looked into.

The fabrics stay apart, in the order of D202 and D206 (`fabric_presets`, `wheel_probe`,
`fabric_garments` hold it):

| at 44 | denim | calico | wool | silk | jersey |
| --- | --- | --- | --- | --- | --- |
| Cusick, % (before) | 82.5 (73.9) | 48.6 (45) | 42.7 (38.8) | 27.2 (27.2) | 18.5 (15) |
| hem of `gonna-ruota`, cm² (before) | 1,681 (1,492) | 1,302 (1,262) | 1,232 (1,199) | 1,109 (1,109) | 1,000 (967) |
| hem of `abito`, cm² (before) | 1,677 (1,484) | 1,317 (1,279) | 1,238 (1,204) | 1,133 (1,132) | 1,052 (995) |

Wool is 5.4% under calico on the wheel skirt and 5.9% on the dress (4.96% and 5.9% before); denim
stands 29% and 27% over calico (18% and 16%). No hinge of silk is sharper than it was.

The step, `headless --until-still`: the median of the solve in a frame of two steps, ms, the
binary with the seams alone and the one with the load run in turn four times each (the machine is
shared; the budget is 8): the dress 4.23 to 4.39 and 4.20 to 4.31; the skirt on its elastic 3.56
to 3.57 and 3.58 to 3.59; the wheel skirt 3.49 to 3.56 and 3.49 to 3.53. The 95th percentile is
under 5.8 in all. Nothing that can be told from the noise.

The suite of `mou-sim` (53 binaries) and 96 test binaries of `mou-core` pass; the test of the law
is `fabric_presets::a_crushed_thread_pushes_back_with_the_load_that_buckles_it`.

## What is left

- **A garment with a flounce is still crushed**, above. The cure is in the contact of the flounce
  with the garment beside it, not in the law of the thread.
- **The gathers themselves are not drawn.** Under an elastic the cloth is crushed by 1.4 over 150
  to 200 mm whatever the law: the folds of a gather are a few millimetres wide. The measure of
  this note is what a shader needs: per pixel, the smaller principal stretch from the derivatives
  of the place and of the paper, and fine folds across it where it is under 1. No vertex, no
  pattern, no file.
- **75 mm and not 60**: with silk left out, 60 may be tried again (the wheel skirt in denim came
  to 33 cm² crushed, the skirt on its elastic to 557).
- **A ring of pairs is not closed in one sweep**: what is left where four pieces meet is `|f − b|`
  of what it was. The four vertices solved as one (to their centre of mass) would leave nothing;
  it needs a constraint of its own.
- The waves of a flounce, the armholes, the folds of silk and the hem at the sides of a lengthened
  bodice were not touched.
