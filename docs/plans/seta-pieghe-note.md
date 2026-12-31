# The folds of silk close like a pressed crease (30 December 2026)

In silk a skirt at rest showed folds one column of the mesh wide (15 mm), at 168° to 173°: 47 and 62 mm from
the centre back and 19 mm from the side seam on `gonna-ruota` (`occhio-note.md`, "The sharp fold"). Real silk
falls in soft loops. This is why, and the cure.

## How it is measured

`crates/mou-core/tests/fold_probe.rs`. A fold is read hinge by hinge: the angle between the two triangles on
an edge, 0° flat, 180° back on itself.

```text
MOU_ONLY=gonna-ruota,abito MOU_FABRIC=seta MOU_FOLD_LINES=1 CARGO_INCREMENTAL=0 cargo test -j 4 \
    -p mou-core --release --features gpu --test fold_probe printed -- --ignored --nocapture
```

`MOU_FOLD_EVERY=20` prints the folds on the way, `MOU_FOLD_TOUCH=off` wears the garment without the contact
of cloth on cloth, `MOU_FOLD_SECTION=<folder> MOU_FOLD_Y=820,700` draws the garment cut by a horizontal
plane, whole and from near: at the zoom of `eye_sheet` a fold of 15 mm is four pixels and the sheets of
before and after look alike; the sections and the near views are where it shows.

## What it was

Size 44, at rest, before the cure:

| | hinges past 90/120/150° | sharpest | hem, cm² |
|---|---|---|---|
| `gonna-ruota` silk | 82 / 58 / 32 | 172.5° | 1105.7 |
| `gonna-ruota` jersey | | 168.6° | 962.7 |
| `gonna-ruota` calico, wool, denim | 0 | 75.4°, 59.2°, 40.8° | 1261.8, 1199.3, 1492.2 |
| `abito` silk | 38 / 22 / 12 | 169.3° | 1138.2 |
| `abito` jersey | | 170.0° | 988.4 |
| `abito` calico, wool, denim | | 91.3°, 75.8°, 36.3° | 1279.2, 1204.2, 1483.8 |

The other garments in silk and jersey: 151° to 175° (`abito-volant` 174.9°, `tuta` in jersey 173.5°). All fifty
cases at rest, no crossing. On the wheel in silk the lines of folded hinges are 15 hinges 19 mm from each side
seam (mean 155°, y 641 to 950) and 8 hinges 47 mm from the centre back (172°), with 6 more at 62 mm.

172.4° is `180° − 2·asin(1/15)`: two layers a thickness of the contact apart (2 mm) one step of the lattice
(15 mm) from the fold. The fold is closed as far as the contact lets it.

## The four candidates

- **The rest criterion: no.** With the rest never called (1290 steps) the folds are the same, 172.5° to 173°.
  They form as the growth ends (127.6° at step 88, 164.5° at 128, 172.3° at 148) and do not move after.
- **Compression along the hem: no.** With the threads pushing back in full, a tenth and a hundredth
  (against the thousandth of D79) the fold is still at 172°; it only moves a column, to 32 mm from the seam.
- **The contact: it is the stop, not the cause.** Without it the fold closes to 179.9° and the cloth crosses
  itself in 334 places. The contact holds the layers at its thickness and no closer.
- **The quadratic bending energy: yes.** Below.

## Why the quadratic model lets a fold close

The bending of `cpu::bend` is Bergou et al. 2006: `E = ½·k·|q|²`, `q = Σ kᵢxᵢ` the mean-curvature normal of
the hinge. For a hinge folded by θ, `|q| = c·2·sin(θ/2)` with `c² = |e|²/(A₀ + A₁)`, so

    E = k·c²·(1 − cos θ),    torque = k·c²·sin θ.

The torque is largest at a right angle and falls to nothing at 180°. Past 90° the more a hinge is folded the
less it resists, and folded flat it does not resist at all: any load that takes it well past the right angle
takes it all the way. A real sheet does the opposite: a strip laid back on itself with its two layers a
distance `g` apart turns in a loop of radius `g/2`, and the energy of that loop, `½·B·π/r`, grows as `1/g`.

And the force itself is wrong there. `−∂E/∂xᵢ = −k·kᵢ·q`: along `q`, which for a hinge folded nearly flat lies
in the plane of its two triangles. It does not turn them, it squeezes them towards the edge, against the
threads; pushed, the threads give way a thousand times more easily than pulled (D79). This is why the trial
with the gain in θ/sin θ changed nothing (`ruota-note.md`): it made the same force larger, in the same
direction. The folded hinges of jersey keep half their width beside the fold ("width kept 0.50" in the
probe).

On a strip of silk laid back on itself on a table (`cpu_fold::silk_laid_back_on_itself_keeps_a_loop`, the
CPU reference, lattice of 15 mm, contact of the product) the quadratic term alone comes to rest at 172.0°,
the two layers 2.0 mm apart one step from the fold: the crease of the skirts, in twenty lines. And not of
silk alone: laid back on itself every fabric closes, calico at 171.3°, wool at 169.5°, denim at 168.1°,
jersey at 167.2°. In a garment the stiffer ones are only seldom taken that far past the right angle.

## The cure: past 105°, a torque that grows as the fold closes

`cpu::fold`, and the second loop of `shaders/bend.wgsl`. The energy of a folded hinge that goes as one over
the distance between its layers, and its torque:

    E = k·c²·2/√(1 + cos θ),    torque = k·c²·sin θ·(1 + cos θ)^(−3/2).

`√(1 + cos θ) = √2·cos(θ/2)` is that distance over twice the height of the triangles, so `E ∝ 1/g`, as the
loop. The factor 2 makes the torque that of the quadratic model at the right angle; the loop itself, on a
square lattice, gives `π/√2 = 2.22`. At 120° the torque is 2.4 times the quadratic one's peak, at 150° ten
times, at 172° eighty.

What is added to the pass is the difference of the two torques, `τ = k·c²·sin θ·((1 + cos θ)^(−3/2) − 1)`,
faded in between 105° and 120° by a smooth step of the cosine (`FOLD_FROM_COS`, `FOLD_WHOLE_COS`). In all a
hinge resists with 1 at 90°, 0.966 at 105°, 1.17 at 110°, 1.78 at 115°, 2.45 at 120°: where the torque fell to
nothing it now sags by a thirtieth and then rises without end.

It is applied along the gradient of the fold angle (Grinspun et al. 2003, "Discrete shells"; the four
directions are those of Bridson et al. 2003, "Simulation of clothing with folds and wrinkles"):

    ∇₂θ = ±n₀·|e|/|n₀|²,  ∇₃θ = ±n₁·|e|/|n₁|²,
    ∇₀θ = −(1 − f₀)·∇₂θ − (1 − f₁)·∇₃θ,  ∇₁θ = −f₀·∇₂θ − f₁·∇₃θ,

`f` where the foot of each opposite vertex falls on the edge. These turn the triangles about the edge and
neither push nor turn the hinge as a whole. The step is one step of Newton on the hinge, damped by the
compliance as every pass is: `Δxᵢ = −wᵢ·τ·∇ᵢθ / (τ′·Σⱼ nⱼ·wⱼ·|∇ⱼθ|² + α̃)`, `τ′` the slope of `τ`, `nⱼ` the
hinges of the vertex (the mass splitting of the pass). Where the fabric is soft it is the force; where it is
stiff the step is at most `τ/τ′`, which never takes a fold back under 103°
(`cpu_fold::the_torque_of_a_fold_is_that_of_a_loop`). `c²` is read from the two weights of the hinge the pass
already has and the areas as they are: nothing new is stored or bound.

Only once the cloth is whole (`growth` at 1, `FOLD_GROWTH`), as the crease of the skin (D203): while the
garment grows out of its squashed start it is folded everywhere and nothing of it is a fold of the fall.

### Which law

The family `E/kc² = ((1 + cos θ)^(−p) − 1)/p + 1` joins the quadratic energy at 90° for every `p`. Measured
on the product (size 44, silk, the sharpest hinge at rest), each law taken from the right angle on:

| law | wheel | dress |
|---|---|---|
| quadratic (before) | 172.5° | 169.3° |
| a torque linear in θ past 90° | 121.9° | 143.9° |
| `p → 0`, `tan(θ/2)` | 118.4° | 135.0° |
| `p = ½`, one over the gap | 109.9° | 126.3° |
| `p = 1` | 106.4° | 120.5° |
| `p = ½` faded in from 90° to 120° | 114.7° | 126.4° |
| `p = ½` faded in from 105° to 120° (kept) | 117.9° | 126.7° |

`p = ½` is the one with a reason (the loop) and it leaves no hinge past 150° in any garment at 44; `p → 0`
left jersey with a few at 158°.

### Why from 105° and not from the right angle

The two torques meet at 90°, and the first law started there. It cured silk and broke two tests that hold
how calico hangs, neither of them about folds:

- `wheel_twins`: the two sides of the wheel skirt in calico at 54 came 5.3 mm from each other's image
  (limit 5.0, before 4.7). That skirt rests with a hinge at 90.3°. The loop's torque meets the quadratic
  one's at 90° in value and not in slope (1.5 against 0): the stiffness of a hinge jumped there.
- `drape_fall::a_garment_of_which_a_part_slides_off_is_not_said_still`: the half skirt at 38 in calico,
  which slides off and lies in a heap, was given up as a garment at rest instead of falling for ever.

Faded in from 90° to 120° both passed, the first with 4.9 mm of 5.0; the hem of the wheel in calico closed
0.4 cm² less (1261.4 for 1261.8), which took wool over calico from 0.9505 to 0.9508 of a limit of 0.951
(`wheel_probe::the_hem_tells_the_fabrics_apart`). That is the push of a hundredth of the torque on the six
to ten hinges that calico folds to 91° to 94° for a few steps of the fall.

From 105° the quadratic model is left alone where it has lost a thirtieth of its torque and nothing snaps
yet. Calico, wool and denim on the wheel and on the dress at 44 are then the same as before to the last
digit printed (hem, sharpest hinge, steps to rest), and so are 25 of the 50 cases measured before, every one
that folds nowhere past 105°. In `wheel_twins` calico is as before at eight sizes of nine (0.6 mm for 0.5
at 38) and at 54 stands at 4.7 mm. No limit of a test was changed.

### The second loop

Written inside the loop of the quadratic term the fold cost the order of the fabrics: wool on the wheel
went from 1199.3 to 1200.7 cm² of hem, 0.9512 of calico against the limit of 0.951
(`wheel_probe::the_hem_tells_the_fabrics_apart`), and wool has no hinge past 60°. The same happened with the
term compiled in and never taken: Metal rounds the quadratic term differently when the loop holds more. As
a loop of its own after the first, left at once while the cloth is not whole, a build in which the fold is
never taken gives the numbers of before to the last digit. Do not merge the two loops.

## What it gives

Size 44, at rest (steps of before in brackets):

| | hinges past 90/120/150° | sharpest | hem, cm² | steps to rest |
|---|---|---|---|---|
| `gonna-ruota` silk | 58 / 0 / 0 | 117.9° | 1108.5 | 384 (424) |
| `gonna-ruota` jersey | 120 / 30 / 0 | 148.1° | 966.6 | 392 (344) |
| `gonna-ruota` calico, wool, denim | 0 | 75.4°, 59.2°, 40.8° | 1261.8, 1199.3, 1492.2 | as before |
| `abito` silk | 28 / 10 / 0 | 126.7° | 1132.2 | 344 (368) |
| `abito` jersey | 44 / 4 / 0 | 125.5° | 995.3 | 352 (360) |
| `abito` calico, wool, denim | 4, 0, 0 | 91.3°, 75.8°, 36.3° | 1279.2, 1204.2, 1483.8 | as before |

On the wheel in silk the lines at the centre back and at the side seams are gone: no hinge past 120°. On
the dress the line 34 mm from the side seam stands at 125° with its layers 9.7 mm apart, where they lay on
each other.

The nineteen garments in the five fabrics at 44: the 89 that can be worn come to rest without a crossing
(`gonna` in every fabric and `corpetto` in silk slide off the body, as before), and none has a hinge past
150°. The sharpest are jersey on the wheel, 148.1°, and silk on the long dress, 136.7°. The fifty measured
before took 18,496 steps to rest and take 18,128: `abito-volant` in wool 400 for 1016.

Sizes 38 and 54 in silk and jersey, the nineteen garments: the 70 that can be worn at rest, no crossing.
Hinges past 150° on the three garments with the most:

| | before: 38 silk, 38 jersey, 54 silk, 54 jersey | now |
|---|---|---|
| `gonna-ruota` | 64, 42, 22, 44 | 4, 0, 0, 4 |
| `abito` | 24, 24, 8, 18 | 0, 0, 0, 0 |
| `abito-volant` | 32, 6, 32, 20 | 4, 0, 0, 0 |

Three cases keep four hinges past 150°: the wheel at 38 in silk (159.7°; a line of six hinges 32 mm from
the centre back, mean 149°, its layers 7.2 mm apart where they were 2), `abito-volant` at 38 in silk
(153.6°, layers 8.9 mm apart) and the wheel at 54 in jersey (151.6°, the cloth beside the fold crushed to
half its width). They are loops and not creases, but narrow ones.

The stiffer fabrics change where the cloth was folded past 105°, and nowhere else. At 44 that is where the
body presses it into a fold: the armpit of `corpetto-manica-lunga` (calico 143.0° to 118.5°, wool 141.5° to
117.3°), the crotch of the trousers (calico 128.9° to 114.4°, wool 119.9° to 112.1°), the long dress between
the legs (calico 136.6° to 114.8°, wool 120.8° to 114.0°). Denim folds past 105° in no garment at 44 and is
the same everywhere. At 38 the skirts of calico fold as well, and open: the wheel from 140.1° to 120.8°, the
dress from 133.2° to 112.3°. In the pictures of the whole garment calico before and after cannot be told
apart.

The strip on the table: silk at 111.8°, the layers 8.2 mm apart one step from the fold, the far end still
lying 2 mm over the start, at rest after 142 steps where it took 450. Calico at 112.7° and 10.7 mm, at rest
after 83.

The order of the fabrics by the area of the hem holds, and the pair nearest the limit has not moved: on the
wheel wool over calico 0.9505 (limit 0.951) as before, silk over wool 0.924 (0.922), jersey over silk 0.872
(0.871); on the dress 0.941, 0.940 (0.945), 0.879 (0.868).

The solve of the fall, 95th percentile of `headless --until-still`, old and new shader run in turn four or
five times on a Mac shared with other work (budget 8 ms): the dress 5.19 and 5.16 ms, the dress with the
flounce 5.93 and 6.2 (5.85 to 6.64), the wheel skirt with the flounce 5.57 and 5.93. The medians go up by
0.15 to 0.3 ms (3.82 to 4.03, 4.63 to 4.93, 4.37 to 4.52): the second loop, which reads every hinge once
the cloth is whole. The same steps to rest in all three (368, 392, 408; they are of calico). The criterion
benchmarks were not run.

Pictures of before and after, whole, from near and in section, in the folder of the task
(not kept).

## Two scenes of the contact keep their fold pressed

`cpu_touch::a_strip_folded_in_a_u_lies_on_itself` and the strip of
`the_scenes_hold_with_the_contact_of_the_gpu` lay a strip of the trial cloth and of calico back on itself on
squares of 10 mm and ask that it lie pressed, a thickness apart, and be still in 6 s. They held because the
fold snapped shut. With the fold pushed open the strip keeps a loop, and that loop does not stay where it
is: it pulls the upper half through itself at about 1 mm/s (the free end went from 20 to 71 mm in 30 s),
and under the contact as specified (V1, which the product does not run) the lever of the loop presses the
two layers to 1.26 mm. An open loop rolled before as well: the strip in denim, which never folded past 46°,
crept at 0.2 mm/s with the quadratic term alone. What holds a layer that only rests on another is the
static friction of the contact, and it is not enough against a loop.

That was measured with the law from the right angle. With the law from 105° the strip of the trial cloth
still comes to 1.25 mm of itself under the contact as specified and creeps at 0.6 mm/s; the strip of calico
under the contact of the GPU holds either way (least 1.87 mm, 0.68 mm/s against 1.27).

Those two scenes are run with the cloth not whole (`cpu_touch::pressed`), so that they stay what they
were, the hardest case for the contact; nothing of their limits changed. The strip with its loop, on the
lattice and with the contact of the product, is held in `cpu_fold` in silk and in calico: at rest, never
nearer than 0.9 thicknesses, the far end a thickness over the start. No garment was seen to creep.

## What is left

- A loop of stiff cloth lying on cloth rolls (above). On a body nothing was found that does; a strip on a
  table does. The cure would be in the static friction of the contact, or a bending that loses energy.
- The loop is one column of the lattice wide. A fold of silk is rounder than 15 mm lets it be drawn; what
  changed is that its two sides stand apart (7 to 17 mm) instead of lying on each other. A finer lattice
  would now show a rounder fold, which before it did not (the crease only got narrower).
- Between 90° and 105° a hinge is as it was. A fold that a load holds there is 3% softer than at its peak,
  no more; but the law has a dent there and not a reason. Starting at the right angle wants the tests that
  hold calico within 0.1% to be met some other way first.
- At 38 in silk the wheel and `abito-volant` keep a line at 150° to 160° by the centre back (above).
- Jersey on the wheel keeps lines of six to eight hinges at 126° to 152° where the cloth is also crushed in
  its plane (width kept 0.5 to 0.6): the soft compression of D79, not bending.
- The pressed pleats of M12 (`pieghe-30`, `crease.rs`) give a hinge an angle to rest at. A hinge with a rest
  angle past 105° must be left out of `fold`, or the two will fight: `fold` knows of no rest angle but flat.
- The half skirt `gonna` slides off the body in every fabric, before and after: it is not held at the
  waist. In wool it ends as a heap that never rests (539 crossings; 597 before).
