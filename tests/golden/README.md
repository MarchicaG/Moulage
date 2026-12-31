# Reference garments

Two half garments (left side of the body, +X), to be cut twice and mirrored, with no ease, traced
**on the dress form** (the tailoring form, `avatar.form` = 1: as the user traces them with "Dress
form" on) at the Italian size 44. Every `project.json` is the `Document` of the core in JSON:
measurements, form, nodes, lines, pieces and, for the skirt, the edges (hem and allowance). The lines
are anchored to the body, so the same file is good for sizes 38 to 54.

The sizes here are Italian (IT). The names of the pieces are those stored in the files, in Italian:
Davanti (front), Dietro (back), Gonna davanti and Gonna dietro (skirt front and back), Manica
(sleeve), Manica sopra and Manica sotto (upper and under sleeve), Pezzo (piece).

| Garment | Lines | Darts | Pieces |
| --- | --- | --- | --- |
| `gonna/` (skirt) | waist, hip line, centre front, centre back, side | front: none; back: from the middle of the back waist, above the fullest point of the buttocks, 180 mm down (it ends 30 mm above the hip line) | Davanti, Dietro |
| `corpetto/` (bodice) | neckline, shoulder, armhole, side, waist, centre front, centre back | front: from the waist below the bust and from the side 50 mm below the underarm, both towards the bust point, ending 15 mm from it; back: from the middle of the waist towards the shoulder blade, ending 80 mm below it (175 mm), and from the middle of the shoulder towards the shoulder blade, 80 mm | Davanti, Dietro |

The darts are inner cuts: a taut line from the edge to the apex, which starts from a node of the line
of the edge. The lengths are those of size 44, measured on the form. Where they are was chosen by
flattening the pieces at sizes 38 to 54 and looking at where the fabric pulls (`docs/DECISIONS.md`,
"M2 — pince dei capi di riferimento"). The tips are points of the body and follow it: the two front
darts of the bodice end 13–17 mm from the bust point at sizes 38–54; the one of the shoulder starts
from the middle of the shoulder at 44 and stays within 5 mm of the middle.

**The skirt is the garment of the toile.** Traced on the body it ends at the hip line: the document
holds the hem lengthened by 400 mm and a 30 mm allowance at the hem on the two pieces (`edges`), so
whoever opens the example already has the garment to print. Its darts were chosen by measuring them
**flat** (review of M2, M4; `flatten_golden.rs`,
`the_back_dart_of_the_skirt_opens_at_the_waist_and_one_in_front_would_not`):

| Dart | 38 | 44 | 54 |
| --- | --- | --- | --- |
| back (recipe): mouth / greatest width, mm | 7.4 / 12.4 | 6.7 / 11.4 | 0.0 / 7.5 |
| front as it was (3/4 of the waist, 130 mm): mouth / greatest, mm | 0.0 / 6.5 | 0.0 / 1.1 | 0.0 / 0.7 |
| back as it was (1/3 of the waist, 170 mm): mouth / greatest, mm | 3.0 / 9.0 | 0.6 / 8.0 | 0.0 / 9.0 |

In front no dart does any work: on the form the front between waist and hips is almost developable,
and a dart stays closed at the mouth wherever it starts (tried from 0.3 to 0.85 of the waist, 80–130
mm: mouth 0–4 mm, plus `Overlap` at some sizes). At the back the dart opens at the waist up to 46
(1.4 mm); from 48 the hollow below the waist of the form is deeper than the buttocks stand out, and the
dart stays closed at the mouth and takes away 9 mm in the middle, 7.5 at 54 (a "fish-eye" dart): that is
what the body asks for there, not a flaw of the recipe. Shorter (170) or nearer the side it is closed at
the mouth already at 44; longer than 190 mm it gets to 20 mm from the hip line and cuts the piece almost
in two.

How much the fabric pulls and how much is left over in the flat pieces, on the form (mean over the worst
25 cm²), sizes 38 / 44 / 54. Below 4% (`TIGHT_NOTE`) nothing is said; from 4% to 12% (`TIGHT_LIMIT`)
it is a **note** ("close-fitting": the fabric pulls as in a close-fitting garment with no ease); above
12% it is the **warning** "a dart is needed". Left over: a note from 10%.

| Piece | Pulls | Left over | What it says |
| --- | --- | --- | --- |
| skirt front | 4.4 / 2.0 / 2.7% | 4.0 / 2.7 / 3.4% | note at 38 (the belly, by a third of a point); nothing from 40 |
| skirt back | 2.2 / 2.3 / 3.8% | 2.8 / 2.2 / 2.8% | nothing; note from 48 to 52: the seat |
| bodice front | 9.5 / 6.9 / 7.2% | 10.5 / 6.9 / 6.9% | note at every size: the cap of the bust between the tips of the darts |
| bodice back | 5.0 / 3.2 / 5.8% | 5.3 / 4.4 / 6.2% | note at 38 and from 46: shoulder blade and hollow of the back; nothing from 40 to 44 |

No piece has a warning at any of the nine sizes, none is flipped or overlapping, and the edges have flat
the length they have on the form. Counter-check: the front of the bodice **without darts** pulls by
20.4 / 17.9 / 20.0% (warning), with the waist dart alone by 12.5 / 9.9 / 11.7% (warning at 38, note at
the others). The two thresholds are to be confirmed with the toile at the end of M2
(`docs/DECISIONS.md`, "M2-F06").

## The same garments mirrored (`gonna-piega/`, `corpetto-piega/`)

Since M3 the Mirror is on by default: a user traces half a garment and the other half is its mirror
image. `gonna-piega/` and `corpetto-piega/` are **the same garments** (same lines, same darts, same
allowances and hem as `gonna/` and `corpetto/`, which stay as they were: half garments with the mirror
off, the anchor against regressions) traced with the Mirror on (`symmetry: true`): the lines that
arrive at the centre are attached to the middle line of the body, and there are no centre front and
centre back lines (the Mirror gives the centre). The recipe gets them from the half garment: it removes
the two lines along the centres and moves their nodes to the nearest **point** of the middle line,
inside the edge of the mesh if needed (`trace_for_mirror` in `make_golden.rs`, the same one the tests
use): every node stays at its height in the half garment, within 0.5 mm (`centre_nodes.rs`; on the
nearest vertex, as the first recipe did, the back waist went down by 7 mm and the hips by 9, and the
lines arrived at the centre 2° askew for every millimetre).

| Garment | Centre front | Centre back | Why |
| --- | --- | --- | --- |
| `corpetto-piega/` | fold (on the fabric) | **open** | the bodice is put on from the back: it needs the opening |
| `gonna-piega/` | fold | **seam** | a skirt closes at the back; for the toile the last 20 cm at the top are left open (`docs/prova-tela.md`) |

The centre front is on the fold because that is the default (it is not written in the file); the centre
back is written in `edges.centres`. The expected values (`expected.json`) at sizes 38, 44 and 54: all
the seams below 0.08 mm, no warning, only `snug` notes:

| Garment | Size | Pieces | Seams | Greatest difference | Notes | A4 sheets | A0 sheets |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `gonna-piega` | 38 / 44 / 54 | 2 | 3 | 0.003 / 0.003 / 0.045 mm | Davanti / none / Davanti | 10 / 12 / 15 | 1 |
| `corpetto-piega` | 38 / 44 / 54 | 2 | 8 | 0.001 / 0.005 / 0.002 mm | Davanti and Dietro / Davanti / Davanti and Dietro | 6 / 6 / 7 | 1 |

The extra seam of the skirt is the centre back with its copy (the same edge on the two sides,
difference 0). On the fold the centre is straight: the front of the bodice has a **narrower** waist dart
than in the half garment (at 44: 13.0 mm at the mouth against 17.2; from the side 87.8 against 87.8; back
unchanged, 10.1 and 19.2 mm; skirt dart 9.6 mm), because the centre held straight takes up part of the
shape.

## The circle skirt (`gonna-ruota/`)

The garment of the M3 toile (T27, D56, D59): a **half circle** skirt traced on the body with the Mirror
on, without darts (the flare takes what a dart would take): the waist and a line **40 mm below the
waist** (at the hip line the side would stay curved, beyond the 3 mm of bow of D56), the front on the
fold, the back with the seam at the centre (the zip). The hem is lengthened by 500 mm with a 10 mm
allowance (the default: a hem cut in the round is turned up narrow) and opened with a **fan** of 45° for
the line (`edges.fans`, D59): four half pieces of fabric (the two halves of the front on the fold, the
back cut twice) make 180°, a half circle (D59-bis). The file has no ratios: that of each piece is worked
out at every size, so the garment stays a half circle from 38 to 54.

| Size | Fan front / back | Ratio front / back | Side as sewn | Bow of the side at the hips | Worst seam | A4 sheets | A0 sheets |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 38 | 44.996° / 45.000° | ×2.99 / ×3.20 | 541.6 mm, sides equal within 0.001 | 0.3 / 0.6 mm | 0.000 mm | 14 | 1 |
| 44 | 44.996° / 45.002° | ×1.96 / ×2.19 | 540.0 mm, within 0.002 | 0.0 / 0.0 mm | 0.002 mm | 15 | 1 |
| 54 | 44.998° / 45.000° | ×1.40 / ×2.18 | 541.9 mm, within 0.001 | 0.0 / 0.0 mm | 0.000 mm | 17 | 1 |

**The hem** (M3-T30c, `crates/mou-core/tests/hem_level.rs`). Lengthened, every point of the hem is 500 mm
from the hem line (400 on `gonna` and `gonna-piega`), except where it meets a side that leans over the
hem: there the end, which follows the seam for exactly 500 mm, stays shorter and the hem reaches it in
30 mm (4.65 / 1.23 / 5.79 mm at the side of the back at the three sizes; 1.0 mm at most on the other two
skirts). Before, it was shorter in the middle of the panel: front 492.6 / 493.1 / 482.5 mm, back
498.6 / 499.4 / 497.8.

**Between one point and the next too** (M3-T30f). The flat hem has few points, and between two points the
lengthened hem was a chord, up to 1.3 mm inside its level and 2.4 outside. Now `drop_hem` adds a point
where a chord leaves the level by more than 0.02 mm (down to chords of 2 mm): outside the blend the hem
is at 500 mm (400 on the other two skirts) within 0.02 mm along the chords.

**The hollows are rounded** (review of M3 stage D, M1). Where the flat hem line is hollow towards the new
hem, the line 500 mm from it turns in less room, and where the hollow turns in less room than the
lengthening it ends in a point: up to 16° on the front of `gonna` from 46 up (15.95° at 50 with +125),
14.1° on `gonna-piega`, 5.7° on the circle. Now `drop_hem` closes the hollows of the level with a disc of
100 mm (smaller, down to 10 mm, where the hem would go out by more than 1 mm): the hem is the level where
the disc touches it and the arc of the disc where it does not get in. At the nine sizes, with every
lengthening from +100 to +1000, on the three skirts and on the full circle the hem turns by at most 2.6°
from one chord to the next outside the blends (`a_hem_has_no_corner_at_any_size_or_drop`), and it is
**beyond** the 500 (or 400) mm by at most 0.94 mm near the hollows (front of `gonna` at 50; 0.74 on
`gonna-piega`, 0.08 on the circle), within 0.02 mm elsewhere. On the golden garments, along the chords:
`gonna` +0.07 / +0.10 / +0.39 mm at the three sizes, `gonna-piega` +0.04 / +0.09 / +0.40, `gonna-ruota`
+0.05 / 0 / 0.

**On the fold the hem arrives square** (review of M3, M1). A piece on the fold goes on beyond the fold,
turned over, and so does its hem: lengthened, the hem is 500 mm from the old hem and from its reflection
in the line of the fold, the hollow across the fold is closed like the others (here with a disc of 200 mm,
and the hem may go out up to 3 mm beyond the level), and the end is where that line meets the fold, on the
line of the fold. Before, from +750 up, the hem left the fold up to 10.2° out of square (`gonna-ruota` 38 at
+875; `abito` 8.8°): opened out, the piece had a point at the centre front. Now at the nine sizes, from
+100 to +1500, over the first 10 mm of hem (`a_hem_leaves_the_fold_square`): `gonna-ruota` at most 1.60°,
`abito` 1.59°, `gonna-piega` 0.89°; beyond the level beside the fold at most 2.39 mm (`gonna-ruota` 38 at
+800), 1.84 mm on the dress, nothing on `gonna-piega`. The fold lengthens by what is needed: on the golden
garments by 500.88 / 500.15 / 500.17 mm on `gonna-ruota` at the three sizes (it was exactly 500), 400.03
on `gonna-piega` at 38.

**Opened, the hem stays where it was** (M3-T30e). Until T30e the opening raised the front by 4.3 – 4.7 mm
in the middle of the panel: the slashes went from a fraction of the hem to the same fraction of the waist,
and with a side out of square they were not square to the waist. Now every slash has its hinge at the foot
of the normal of the hem, and the part of the hem that sticks out beyond the waist, beside the side, is a
fan round the corner of the waist (`mou_pattern::spread`, "The rule"). Distance of the hem from the waist
on the printed piece:

| Size | Front lengthened (at the points and along the chords) | Front opened, before T30e | Front opened, now | Back opened, before T30e | Back opened, now | Hem line – waist, flat (front / back) |
| --- | --- | --- | --- | --- | --- | --- |
| 38 | 539.4 – 541.6 | 539.4 – 546.3 | 539.4 – 541.8 | 539.6 – 543.3 | 538.5 – 543.3 | 39.4 – 41.6 / 40.0 – 43.2 |
| 44 | 539.2 – 540.0 | 540.0 – 544.4 | 539.2 – 540.0 | 536.9 – 540.3 | 537.4 – 540.5 | 39.4 – 40.0 / 38.3 – 40.1 |
| 54 | 538.8 – 541.9 | 540.8 – 546.1 | 538.8 – 541.9 | 533.0 – 540.2 | 531.3 – 540.5 | 38.8 – 41.9 / 36.7 – 40.2 |

The opened hem is redrawn through a point every 5 mm of the lengthened hem, so it is where that one is:
the opened front leaves the range of the lengthened one by 0.16 / 0.01 / 0.00 mm at most
(`the_opening_leaves_a_hem_where_it_was`). What is left between this and "540 everywhere" is the band
between the waist and the hem line, flat, which is not equally wide (last column: it is the flattening):
the printed front is the band plus 500 mm within 0.2 mm. The minimum of the back is beside the side: the
blend, where the opening raises the hem by 0.7 / 0.8 / 1.3 mm.

**The opened hem has no teeth** (M3-T30e, `spread_golden.rs`, `an_opened_edge_has_no_teeth`). Before, the
opened edge was a saw: between the two lips of every slash the outline ran square to the slash, not along
the edge (alternating turns of ±8.9° / ±3.8° at 44, front / back; ±12.8° / ±17.5° at 54). Now the edge is
redrawn through one point of every wedge and always measures ratio × length: alternating turns
(front / back) ±0.77° / ±0.57° at 38, ±0.83° / ±0.16° at 44 and ±0.70° / ±0.87° at 54 (with T30e they were
±1.10° / ±0.99°, ±0.65° / ±0.55° and ±1.28° / ±2.09°; with the points of the level not yet rounded the
front of 38 was at ±1.78°). The opening alone adds at most ±0.51° to them. The greatest that is left, on
the back of 54, is in the blend beside the side.

The full circle (90° for each half piece, 360° the garment) is not a golden: the test `wheel_golden.rs`
takes it to the nine sizes with the same criteria (fan within 0.1°, ratio ≤ 6: ×5.2 and ×5.6 at 38, sides
sewn within 0.01 mm, bow ≤ 3 mm, no refusal); it fits on A0 at 54 too.

## The bodice with a puff sleeve (`corpetto-manica/`)

The garment of the toile of stage D (M3-T34, T35): `corpetto-piega` with **10 mm of ease** (`fit.easeMm`,
"Roomy") and a **short sleeve** traced on the arm: the armhole of the bodice is the sleeve head, a
smooth ring of eight nodes halfway between underarm and elbow is the lower edge, a smooth line under the
arm from the underarm to the ring opens the tube (the sleeve is sewn to itself). Piece "Manica", cut twice
and mirrored. It is a **puff** sleeve: the sleeve head opened ×1.4 (it is gathered into the armhole: the
seam compares the sides as sewn) and the lower edge with "Gather" on and opened ×1.6 ("Gather" first, then
the opening). No lengthened hem.

Beside it, `tracciata.json` is the same garment with the sleeve as traced (same lines, pieces and ease, no
opening): the example "Bodice with sleeves"; the golden garment is the example "Puff sleeve". It is not a
golden garment of its own (it has no `project.json` and no expected values), but the recipe writes it and
`golden_recipes.rs` compares it byte for byte.

| Size | Sleeve head printed / sewn | Armhole of the bodice | Under the arm (two sides) | Lower edge gathered | Worst seam | A4 sheets | A0 sheets |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 38 | 502.96 / 359.25 mm | within 0.003 mm | 102.45 / 102.45 mm | from 460.0 to 287.5 mm | 0.007 mm | 9 | 1 |
| 44 | 594.07 / 424.33 mm | within 0.009 mm | 89.20 / 89.20 mm | from 516.0 to 322.5 mm | 0.009 mm | 10 | 1 |
| 54 | 653.23 / 466.60 mm | within 0.004 mm | 74.08 / 74.08 mm | from 567.5 to 354.7 mm | 0.004 mm | 11 | 1 |

`snug` notes on Davanti, Dietro and Manica at the three sizes. The printed sleeve head turns by no more
than 8.4° between two segments (threshold 15°). The seams of the expected values are compared **as sewn**
(an opened side counts as its printed length divided by the ratio, as `sewnMm` of the protocol): for the
other garments, with no opened sides, nothing changes. `sleeve_golden.rs`
(`the_golden_puffed_sleeve_is_sewn_at_every_size`) opens the file as the UI does and checks at the three
sizes that the sewn sleeve head equals the armhole, that the two sides under the arm are equal, the
gathering of the lower edge and the PDF.

## The dress (`abito/`)

The reference dress of M3 (T41): the bodice of `corpetto-piega` with its four darts, without sleeves, and
below its waist the half circle skirt of `gonna-ruota` (the line 40 mm below the waist, hem +500 mm with a
10 mm allowance, fan of 45° for the line). Bodice and skirt **share the waist line and its nodes**, that of
the side too: the two side seams arrive at the same node. The Mirror on, the front on the fold, the centre
back sewn on the bodice and on the skirt (the zip), **5 mm of ease**. Pieces "Davanti", "Dietro" (bodice),
"Gonna davanti", "Gonna dietro", all cut twice and mirrored. At the waist the mouth of the darts of the
bodice divides the front and the back into two stretches each: the skirt opens as a fan all the same (the
probe of T41, `dress_golden.rs`, at the nine sizes: fan within 0.01°, no refusal, no flipped piece).

| Size | Waist as sewn: front (2 stretches) / back (2 stretches), bodice = skirt within | Fan front / back | Ratio front / back | Printed hem front / back | Worst seam | Notes | A4 sheets | A0 sheets |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 38 | 100.34 + 54.60 / 74.51 + 86.32 mm, 0.003 | 44.996° / 45.000° | ×2.96 / ×3.12 | 578.8 / 585.4 mm | 0.003 mm | Davanti and Dietro | 18 | 1 |
| 44 | 117.12 + 69.19 / 91.42 + 98.14 mm, 0.005 | 44.996° / 45.005° | ×1.94 / ×2.14 | 609.4 / 612.6 mm | 0.005 mm | Davanti | 20 | 2 |
| 54 | 140.20 + 97.06 / 122.29 + 126.41 mm, 0.003 | 44.998° / 45.000° | ×1.38 / ×2.17 | 661.2 / 670.5 mm | 0.003 mm | Davanti and Dietro | 23 | 2 |

The notes are `snug` of the bodice (the front pulls by 10.5 / 7.7 / 8.2%, the back by 5.1 / 3.6 / 6.7%);
the skirt does not pull (below 2%). `dress_golden.rs` fixes the criteria at the three sizes down to the
print on A4 and A0, and the probe at the nine; `spread_incremental.rs`
(`any_steps_on_the_dress_are_those_of_a_new_engine`) mixes fan, hem, sizes, ease and Undo and compares
with a new engine at every step. It is the example "Dress".

## The guided skirt (`gonna-guidata/`)

The skirt that the first-run guide leads to (M5-T03, D106), made **only** of the steps the guide can ask
for (`GUIDED_STEPS` in `make_golden.rs`): on a new document (Mirror on, "Dress form" on, size 44) "Trace"
the waist, the hip line and the side; one tap on the area in front and one on the area at the back between
waist and hips; the hem (the hip line) dragged down by 400 mm on the table; the centre back of the back
piece made "Seam" (the zip). No dart, no name for the pieces (printed "Pezzo 1", "Pezzo 2"), default
allowances (10 mm, at the hem too), the front on the fold (the default). The three traced lines have no
nodes in common: they cross, and the side goes on above the waist and below the hips, outside the pieces.

| Size | 38 | 40 | 42 | 44 | 46 | 48 | 50 | 52 | 54 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Worst seam, mm | 0.004 | 0.002 | 0.005 | 0.002 | 0.009 | 0.000 | 0.008 | 0.008 | 0.006 |
| Pulls at most, % | 4.5 | 3.6 | 3.6 | 3.4 | 4.4 | 6.0 | 6.3 | 6.1 | 6.0 |
| `snug` notes | front | — | — | — | front | both | both | both | both |
| A4 / A0 sheets | 10 / 1 | 13 / 1 | 13 / 1 | 14 / 1 | 14 / 1 | 14 / 1 | 14 / 1 | 14 / 1 | 14 / 1 |

Two seams (the side and the centre back with its copy), no warning, nothing blocked, the PDF comes out on
A4 and A0. Without darts the fabric stays below the threshold of the warning (12%) at every size: the
"close-fitting" note from 48 is the seat, as on `gonna` from 48 to 52. The fit setting does not remove it
(with "Roomy" 4.3 / 5.8–6.0%, with "Loose" 4.0 / 5.3–5.8%): it is the shape, not the measurement.
`crates/mou-core/tests/guided_skirt.rs` checks the nine sizes and that the file is what the recipe
writes; the hem holds from +100 to +700 mm (at +900 the back does not fit on an A0).

The files are not written by hand: the recipe `crates/mou-core/examples/make_golden.rs` produces them from
the reference points and lines of the body, with the edits of the engine.

```sh
cargo run -p mou-core --release --example make_golden                    # rewrites the files
cargo run -p mou-core --release --example make_golden -- --png target/forma # and the PNGs to look at
cargo test -p mou-core --release --test flatten_golden pictures -- --ignored # and the flat pieces (SVG in target/forma)
```

`crates/mou-core/tests/golden_recipes.rs` checks that the files are byte for byte what the recipe writes,
that every line is a valid path with no defect for the cut at the three sizes, that the darts have their
lengths and point at the bust point; `piece_golden.rs` and `flatten_golden.rs` fix the edges of the
pieces, the numbers above, what every piece says and the two counter-checks. If the recipe (or the body)
changes, regenerate the files, look at the PNGs and at the flat pieces, and update the expected values.

There is no engine API yet to load them in a test or in a benchmark: include the recipe as a module
(`#[path = "../examples/make_golden.rs"] mod make_golden;`) and use
`make_golden::replay(&mut Engine::new(), &doc)`, which makes the same edits again with the same ids.

## The one-shoulder dress (`abito-monospalla/`)

The first garment that is not the same on the two sides of the body (M6-T01): Mirror off, every piece
traced whole and cut once, 5 mm of ease. The recipe is `build_one_shoulder` in `make_golden.rs`; lines and
points are listed in `docs/plans/M6-note.md`, "Da M6-T01".

| Part | Lines | Darts | Pieces |
| --- | --- | --- | --- |
| bodice | left shoulder (from the strap, at 0.3 between the neck and the tip of the shoulder), left armhole, two sides, waist all the way round, two necklines from the strap to the right underarm | from the waist and from the side towards each bust point, ending 15 mm from it; from the waist towards each shoulder blade, ending 80 mm from it: six | Davanti, Dietro |
| skirt | ring 40 mm below the waist, two sides | none | Gonna davanti, Gonna dietro |

The skirt is a **half circle**: a fan of 90° for each of the two pieces, hem lengthened by 420 mm (460 mm
below the waist). The full circle can be sewn at every size, but no piece of its skirt fits on an A0 sheet
(1402 mm at 38 with the hem at +500, against 1169) and the print on A0 stays blocked; 420 mm is the
longest hem, in steps of 10, that still fits at 54 (skirt front 1154 mm).
`crates/mou-core/tests/one_shoulder.rs` checks the nine sizes: 19 seams, all below 1 mm (the worst
0.039 mm, at 40), no refused piece, no warning, A4 and A0 not blocked; only the `snug` note on Davanti and
Dietro. The same test measures the full circle, so the reason for the half circle stays verified.

## The trousers (`pantaloni/`) and the long sleeve (`corpetto-manica-lunga/`)

The two garments of M7, traced with the Mirror on and **10 mm of ease**. The recipes are in
`crates/mou-core/tests/common/long_garments.rs`; the files are written by
`cargo run -p mou-core --release --example make_garments`. Trials and discarded choices are in
`docs/plans/M7-capi-note.md`.

- **Trousers**: waist with a dart at the back (180 mm), side down to the ankle, inside leg from the fork
  (35 mm in front of the crotch point) to the ankle, ring at 110 mm from the ground. "Davanti" and
  "Dietro", sewn to their copy along the two centres (the back has a stretch of the centre front too).
- **Long sleeve**: `corpetto-piega` with the sleeve in **two pieces** ("Manica sopra", "Manica sotto"),
  because the arm of the body is bent at the elbow: one seam from the underarm through the hollow of the
  elbow, one from the middle of the back armhole beside the point of the elbow.

The hem of the leg is wide enough as traced (417 mm round at 44); that of the sleeve is opened ×1.3
(241 mm): closed, the hand does not go through. The grainline of the leg is its axis (D156).

| Garment | Size | Seams | Worst seam | Pulls, % | A4 sheets | A0 sheets |
| --- | --- | --- | --- | --- | --- | --- |
| `pantaloni` | 38 / 44 / 54 | 7 | 0.000 / 0.002 / 0.004 mm | front 8.0 / 9.7 / 9.1; back 10.1 / 8.7 / 8.9 | 16 / 18 / 21 | 1 / 1 / 2 |
| `corpetto-manica-lunga` | 38 / 44 / 54 | 13 | 0.007 / 0.005 / 0.006 mm | upper 6.2 / 8.6 / 9.9; under 6.8 / 7.4 / 8.6 | 11 / 12 / 12 | 1 |

Only `snug` notes, no warning at the nine sizes. `crates/mou-core/tests/long_garments.rs` checks the nine
sizes, that foot and hand go through, the grainline along the leg and the fall at the three sizes.

## The jumpsuit (`tuta/`) and the long dress (`abito-lungo/`)

Made with the parts of the two garments above (same recipe, same test, 10 mm of ease).

- **Jumpsuit**: the bodice of `corpetto-piega` without sleeves and the legs of `pantaloni`, sewn at the
  waist; they share the line and the nodes of the waist. The centre back is sewn from the neck to the fork
  (the zip).
- **Long dress**: the dress of `abito` with the skirt down to the ankle (hem +800 mm), opened to 38° for
  each of the four panels (152° in all), and the two-piece sleeve of `corpetto-manica-lunga`. The full
  half circle (45°) does not fit on an A0 sheet from 46 up. The centre front of the skirt is a seam too.

| Garment | Size | Seams | Worst seam | Pulls at most | A4 sheets | A0 sheets |
| --- | --- | --- | --- | --- | --- | --- |
| `tuta` | 38 / 44 / 54 | 20 | 0.007 / 0.004 / 0.006 mm | 10.7 / 9.7 / 9.9% | 21 / 23 / 27 | 2 |
| `abito-lungo` | 38 / 44 / 54 | 21 | 0.007 / 0.005 / 0.005 mm | 10.7 / 8.6 / 9.9% | 32 / 35 / 40 | 3 |

## The blouse (`camicetta/`) and the shirt dress (`abito-chemisier/`)

The two garments buttoned at the front (M8, `docs/plans/M8-bottoni.md`, T6), written by `make_golden` with
the mirror. **Blouse**: the bodice with the puff sleeve (`corpetto-manica`, 10 mm of ease), 12 mm buttons,
centre back on the fold. **Shirt dress**: the `abito` with 15 mm buttons from the neckline to the hem.

| Garment | 38 / 44 / 54: worst seam | Seams |
| --- | --- | --- |
| `camicetta` | 0.003 / 0.009 / 0.007 mm | 11 |
| `abito-chemisier` | 0.003 / 0.004 / 0.003 mm | 15 |

`esempio.json` beside them is the same document after a tap on "Collar" (M10): what the Examples menu
opens. It is written by `examples_closed.rs`, as those with a zip below; the geometry tests use `project.json`.

## The shirt (`camicia/`)

A whole shirt (M10, `docs/plans/M10-colletto.md`, T9): buttons down the front, a shirt collar, long sleeves
gathered into a 60 mm cuff, the hem at the hips, 10 mm of ease. The recipe is `shirt` in
`crates/mou-core/tests/common/long_garments.rs`, written by `make_garments` with the other long sleeves:
`corpetto-piega` without its two waist darts, its waist line lengthened by 200 mm and opened to a fan of 3°
for each piece, a margin of 20 mm there; the two-piece sleeve of `corpetto-manica-lunga` opened ×1.4 at its
end and gathered; then the taps on "Cuff" and "Collar", which move the end of the sleeve up by 60 mm and
bring the 12 mm buttons. The body drawn down to the hip line in one piece does not go flat: the back turns
over at the waist from 40 to 44, and pulls by 15 to 19% at 46 and 48.

| Size | Seams | Worst seam | Pulls at most | Cuff, finished | A4 sheets | A0 sheets |
| --- | --- | --- | --- | --- | --- | --- |
| 38 / 44 / 54 | 11 | 0.005 / 0.004 / 0.007 mm | 11.4 / 8.7 / 9.8% | 216 / 232 / 245 mm | 19 / 21 / 21 | 2 |

The hand goes through the cuff closed at every size, so it has no opening and no button.

## The trousers with a fly (`pantaloni-patta/`)

The `pantaloni` with two more gestures, written by `make_golden`: "Zip" at the centre front, which makes
the fly (16 cm, D209), and the 40 mm waistband. It is also the example "Trousers with a fly".

## The garments with a flounce (`gonna-volant/`, `abito-volant/`)

Written by `make_golden`: a garment above with one more gesture. **Skirt**: `gonna-guidata` with a flounce
5 cm deep and of fullness 1.5 in the place of its hem. **Dress**: `abito` with a flounce 8 cm deep and of
fullness 2 caught in the side seam of the skirt, one on each side of the body. Both are examples of the app.

The pieces and the seams of the garment are those without the flounce, to the last digit of
`expected.json`. What it adds there (`flounce`) can be checked by hand: the radius of the inner edge is the
depth over the fullness less one; the inner edges are as long as the line they are sewn to (`diffMm`), which
is the hem in `entry_golden.rs` and the side seam in the edges of `abito`; the outer edges are longer by the
fullness; and the rings are as many as it takes for none to be a whole turn.

| Garment | Inner edges 38 / 44 / 54 | Radius | Rings | Worst seam | A4 sheets | A0 sheets |
| --- | --- | --- | --- | --- | --- | --- |
| `gonna-volant` | 1315 / 1550 / 1792 mm | 100 mm | 3 | 0.004 / 0.002 / 0.006 mm | 15 / 18 / 21 | 1 / 1 / 2 |
| `abito-volant` | 540 / 539 / 542 mm, twice | 80 mm | 2 for each side | 0.003 / 0.004 / 0.003 mm | 21 / 22 / 25 | 2 |

## The garments pulled on by an elastic (`gonna-elastico/`, `pantaloni-elastico/`)

Written by `make_golden`: a garment above with one tap on its waist, the 25 mm elastic (M11). **Skirt**:
`gonna-guidata`. **Trousers**: `pantaloni`. No zip: the waist is cut as wide as the widest
place under it, a few centimetres below the hip line, and 40 mm, so that the garment is pulled on, and the elastic holds it at the length of the line that was traced.

By hand, from `expected.json`: twice the edges of the waist is that width, and every other edge is the one of
the garment without its elastic, to the last digit. The legs are opened above the crotch alone; the corner
this leaves at the waist of the front is rounded, which takes 1 mm of the width.

| Garment | Waist cut 38 / 44 / 54 | Seams | Worst seam | A4 sheets | A0 sheets |
| --- | --- | --- | --- | --- | --- |
| `gonna-elastico` | 931 / 1056 / 1282 mm | 2 | 0.004 / 0.002 / 0.006 mm | 13 / 14 / 17 | 1 |
| `pantaloni-elastico` | 930 / 1054 / 1281 mm | 7 | 0.003 / 0.006 / 0.004 mm | 19 / 21 / 23 | 2 |

## The examples with a zip and a waistband (`esempio.json`)

`pantaloni/`, `gonna-piega/` and `gonna-ruota/` have `esempio.json` beside them: the same document as
`project.json` with a zip and a waistband added. It is the one the Examples menu opens (M8-T19); the
geometry tests always use `project.json`. It is written by `examples_closed.rs`:

```sh
MOU_EXAMPLES_WRITE=1 cargo test -p mou-core --release --test examples_closed
```

## The expected values (`expected.json`)

`crates/mou-core/tests/golden.rs` finds the folders of `tests/golden/`, and for every garment and for sizes
38, 44 and 54 it opens `project.json` as the UI does (`loadDocument`), runs the chain to the end and
compares what the protocol shows with `expected.json`: pieces and seams, printed length of every edge
(0.5%), difference of every seam (below 1 mm, always reported), error of every arc of the edge against the
body (0.5%), no warning, area of every piece (2%), A4 and A0 sheets, PDF that can be exported. The `snug`
and `loose` notes are allowed and recorded in the expected values, so a change shows. The tolerances are in
the test; the file has only the numbers, in order and with few decimals. The file has no input data: the
skirt is checked as it is in the document, with its hem and its allowance.

The expected values are never rewritten on their own. After an intended change (recipe, body, flattening):

```sh
MOU_GOLDEN_UPDATE=1 cargo test -p mou-core --test golden
git diff tests/golden/*/expected.json   # look at every number that changed
```

and make a separate commit with the `expected.json` files alone. With `MOU_GOLDEN_ONLY=<folder>` the test
checks (and with `MOU_GOLDEN_UPDATE=1` rewrites) one garment alone.

The `golden` step of `node scripts/check.mjs` runs the test; with `--strict` it fails if there are fewer
than two garments.
