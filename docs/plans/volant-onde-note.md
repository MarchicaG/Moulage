# The waves of the flounce: the two sides alike

The flounce on the hem of `gonna-volant` did not fall the same on the left and on the right. After
the cures of `occhio-note.md` 22 of the 45 cases (nine sizes, five fabrics) rested within 5 mm of
their mirror image, the worst 187 mm apart. Now all 45 do, the worst 0.1 mm apart. How many waves
there are and how evenly they are spaced is as it was: see "What is left".

Measure and pictures: `mou-core/tests/flounce_waves.rs` (the ignored test; its header says how).

## What the eye minds

Looked at from the front, the side, the back and from under at 38, 44 and 54 in the five fabrics:

1. **The two sides differ**, where they do: in denim at 44 the back is lopsided at first sight, the
   two lobes behind the legs both slid to one side. In the other cases one sees it only from under.
2. **The waves are bunched.** The flounce is not a row of flutes on a smooth hem. The hem itself
   stands in lobes of the radius of the rings (100 mm), the flounce lies on them almost flat like a
   brim, and folds sharply in the valleys between. From the front that reads as a waved band with a
   wing at each side seam.
3. **Their number**: five to eight large ones in denim, seven to twelve in calico and wool, up to
   twenty in jersey, where small ones (5 to 8 mm) stand between large ones (20 mm).

The skirt without the flounce has a smooth front, a lobe at each side and two behind: the flounce
adds the lobes of the front and reshapes all of the hem.

Why the hem takes part: a ring whose inner edge is an arc of radius 100 mm cannot hang flat from a
line that is nearly straight. Either the flounce leaves its plane (flutes), or the line bends to the
radius of the ring (lobes). The skirt above the hem bends at no cost in stretch, so both happen.

## Why the two sides differed

A garment that is its own mirror image, on a body that is, stays one in a fall: the even state is a
solution. Two things take the solver off it and two make that grow.

- **The seed.** Gauss–Seidel solves a triangle before its image or after, never with it
  (`mou-sim/src/color.rs`). In the first 4 to 16 steps the two halves are 0.14 to 0.35 mm apart,
  already on the skirt (a vertex on the fold at the waist 0.085 mm off the middle).
- **While the rings grow** (steps 20 to 70 of the pose `Beyond`) the difference grows 10 to 40 times
  per 16 steps and stops at 25 to 65 mm: calico at 40 and 46, jersey at 42, silk at 40 and 46.
- **The even state is a ridge** in denim at 40, 42 and 44. At step 160 the hem is an even ring of six
  lobes, 6.5 mm from its image; then the two back lobes slide sideways, the distance doubling every
  65 steps, to 190 mm at step 480, at rest at step 792. At 38 the hem has five lobes and at 46 to 52
  six that stay: in between the count does not fit and the pattern leans to one side to make room.

A seed of the size of a rounding would grow the same way, later. No order of solving cures a ridge.

## Tried without effect

**A pose with the waves already in it.** The rows of the flounce turned about the line by
`a·cos(2π n s/L + φ)`, with 6, 8 and 12 waves, 25° and 45°, a crest or a trough on the centre front.
The rest is almost the same whatever the start: calico at 44 has its seven crests at the same
places, denim at 44 ends 182 to 186 mm apart every time, and a wrong number of waves makes calico
and silk worse (23 and 17 to 25 mm). Where the waves rest is set by the skirt, the seams and the
body, not by where they start.

## The cure: the two halves fall as one

`mou-sim/src/mirror.rs`. At the end of every step each vertex and its twin are put where the mean of
one and of the image of the other is, and take the mean of their speeds the same way. That is the
orthogonal projection on the states that are their own image: the nearest even state. It takes out
what the order of solving put in during the step, hundredths of a millimetre, before it can grow.

- **Twins** are read from the pose the fall starts from, all or none: every vertex within 0.01 mm of
  the image of exactly one vertex of the piece its piece faces, the two naming each other, and the
  sides of their triangles as long on the paper. A garment cut differently on the two sides gets
  none and falls as before.
- **Only a garment with a flounce** asks for it. The others keep their bytes: the twin of a vertex is
  in the free word of the rest buffer (`RestVertex::twin`), 0 for them.
- **A hand that takes the cloth stops it**, until the garment is put on again: what is pulled on one
  side is not undone on the other (`ClothState::hold`, `Plan::fall_free`).
- One dispatch per step, per vertex, three buffers, no new buffer.

### Who gets it, and what it costs

Of the garments of `mou-core/tests/flounce_borders.rs` the skirts with a flounce on a closed line
get their twins: `gonna-volant`, `gonna-guidata` and `gonna-ruota`, on the hem and round the waist.
The others fall as before:

- a pleated skirt (`gonna-piega`) is its own image to the bit, but the layers of a pleat start at
  one place, so a vertex has two images in the piece its own faces and the search gives up;
- the dress with a flounce in each side seam: its two flounces are not meshed as images of each
  other (`WornFlounce::facing` is for a hem);
- a flounce that ends at a zip is not its own image, nor is a garment with one.

The search of the twins takes 0.3 to 0.6 ms at packing for 3 500 to 5 800 vertices. The fall,
`headless --until-still --flounce --skirt` by turns with and without, three times each on a machine
doing other work: p95 of the solver 5.39 ms with the pass in the one quiet run, 5.59 and 5.75 ms
without (the others 14 to 17 ms in both); at rest after 416 steps instead of 408. The dress
(`--flounce`) has no twins and is as it was: 392 steps, 5.73 and 5.76 ms.

### Before and after

How far the worst vertex rests from the image of its twin, mm:

| Size | tela | jeans | seta | jersey | lana |
| --- | --- | --- | --- | --- | --- |
| 38 | 0.6 → 0.1 | 4.4 → 0.0 | 20.1 → 0.0 | 0.2 → 0.0 | 2.4 → 0.0 |
| 40 | 29.0 → 0.0 | 174.9 → 0.0 | 56.4 → 0.0 | 20.2 → 0.1 | 1.3 → 0.0 |
| 42 | 0.7 → 0.0 | 102.7 → 0.1 | 21.7 → 0.0 | 36.6 → 0.1 | 0.7 → 0.1 |
| 44 | 0.4 → 0.1 | 186.6 → 0.0 | 0.6 → 0.1 | 10.3 → 0.1 | 0.3 → 0.0 |
| 46 | 25.8 → 0.0 | 0.5 → 0.0 | 66.2 → 0.1 | 20.5 → 0.0 | 20.3 → 0.1 |
| 48 | 0.4 → 0.1 | 0.4 → 0.0 | 3.7 → 0.1 | 39.4 → 0.0 | 34.6 → 0.0 |
| 50 | 34.5 → 0.0 | 0.5 → 0.1 | 0.5 → 0.1 | 40.4 → 0.0 | 0.5 → 0.1 |
| 52 | 8.1 → 0.0 | 0.5 → 0.0 | 0.4 → 0.0 | 9.4 → 0.1 | 15.3 → 0.0 |
| 54 | 0.4 → 0.0 | 0.7 → 0.0 | 0.8 → 0.0 | 7.8 → 0.1 | 38.8 → 0.0 |

All 45 come to rest, in 328 to 536 steps (before 352 to 792).

## What is left

The crests after the cure, and the narrowest and widest gap between two of them as shares of the
mean gap (1.00 to 1.00 would be a row of equal waves):

| Size | tela | jeans | seta | jersey | lana |
| --- | --- | --- | --- | --- | --- |
| 38 | 8 (0.61–1.33) | 5 (0.49–1.55) | 8 (0.36–1.33) | 10 (0.53–1.74) | 8 (0.61–1.33) |
| 40 | 7 (0.79–1.08) | 5 (0.77–1.30) | 7 (0.74–1.18) | 12 (0.59–1.44) | 7 (0.79–1.33) |
| 42 | 7 (0.75–1.40) | 6 (0.52–1.48) | 11 (0.51–1.61) | 11 (0.44–1.91) | 7 (0.70–1.35) |
| 44 | 7 (0.72–1.12) | 8 (0.36–1.33) | 11 (0.28–2.04) | 17 (0.44–1.63) | 7 (0.76–1.35) |
| 46 | 7 (0.69–1.47) | 6 (0.93–1.11) | 16 (0.49–1.48) | 17 (0.52–1.47) | 7 (0.69–1.47) |
| 48 | 10 (0.71–1.29) | 6 (0.88–1.13) | 14 (0.49–1.24) | 19 (0.45–1.56) | 7 (0.66–1.44) |
| 50 | 10 (0.34–1.67) | 6 (0.93–1.10) | 15 (0.52–1.38) | 20 (0.46–1.49) | 10 (0.69–1.38) |
| 52 | 12 (0.68–1.57) | 6 (0.85–1.12) | 15 (0.51–1.88) | 18 (0.41–1.23) | 10 (0.74–1.31) |
| 54 | 11 (0.31–1.89) | 7 (0.66–1.24) | 15 (0.42–1.92) | 17 (0.57–1.79) | 12 (0.47–2.00) |

- **Bunched waves and their number are as before.** The cure makes the two sides alike, not the
  waves equal. Denim from 46 to 52 is an even ring of six; silk and jersey have small waves between
  large ones; where the count changes with the size (calico from 46 to 48, wool from 48 to 50) a wave
  is half made.
- In denim at 40 to 44 the fall now rests **on the ridge**: even and still, but once a hand has
  taken the cloth nothing keeps it there, and it may lean to one side as it did.
- Not tried: a finer mesh for the rings (five sides per wave is coarse for a flute, and stiffens
  it: the lobes of the hem may be cheaper than they should), the stiffness of the seam the flounce
  hangs in (three layers and their allowances keep a real hem from bending to a radius of 100 mm), a
  joint of the rings on the centre front (a change of the pattern).
- The pass is asked for by garments with a flounce only. The wheel skirt leans to one side in silk
  at 52 (17.5 mm, `occhio-note.md`), the same kind of fault; whether the pass cures it was not
  tried, and its bytes would change.
