# State of the work

As of 31 December 2026. The design notes beside this file (`PLAN.md`, `DECISIONS.md`, `plans/`)
are the original ones, in Italian; this page is the short English summary a contributor needs.
Comments in the code that say "review M5-2" or similar name internal reviews that are not
published; the decision numbers (`D116`) are in `DECISIONS.md`.

## Where we are

The first product milestones of `PLAN.md` (M0 to M5) are done, and the work since has been on
garments that close and are finished: zips, buttons, waistbands, facings, pockets, fly, cascading
flounce, shirt collar and cuffs, elastic at waist, sleeves and legs, English as first language. What works is listed in the README.

All checks of `node scripts/check.mjs` pass on macOS (Apple silicon): every test of the workspace
(the check prints how many binaries it ran), the end-to-end tests in the browser, the desktop
build, 21 reference garments at three sizes with matching seams within 0.04 mm, and every
benchmark within its budget.

## In progress, not in this tree

- Pressed pleats and tucks: the pattern, the print and the commands are ready; on the body pleats
  are not shown yet.
- A neckline that keeps its ease instead of sinking. It waits for a decision, because saved files
  would reopen slightly different.
- At another size a line that changes side can leave a gap that belongs to no piece; the fix is
  being reviewed.

## Known limits

Pattern:

- **No pattern has been proven in cloth.** See "Toiles waiting" below.
- A point at the hip hem of a lengthened bodice.
- The steps shown in the app do not say to baste the overlap under a waistband that passes over
  buttons; the PDF does.
- Humps at the hips at size 54 come from the shape of the body.
- "Propose a dart" is switched off: its counter-check did not pass.

Cloth on the body:

- The five fabrics are presets, not measured. Canvas and wool differ in weave, hardly in shape;
  silk folds are hard.
- After many tugs a skirt panel stays crossed about 1 time in 100 in canvas, 1 in 200 in silk.
- The body shows through by up to 0.22 mm at the bust in a few cases, about 1.5 mm at shoulders
  and underarms; it is hidden in drawing, not in the simulation.
- The waves of a flounce are not always even. Along the whole hem of a circle skirt a flounce
  adds 40% of vertices.
- A waistband is drawn on the body but not simulated.
- No linings, no layered garments.

Platforms:

- The CI runs the fast tests on Linux, Windows and macOS, without a GPU. The pinned bytes of the PDFs
  (`crates/mou-core/tests/pdf_bytes.rs`) are known to hold only on one family of CPU and libm.
- Desktop: macOS 26 or later. On Linux the system webview has no WebGPU. Opening a project by
  double click is not done.
- Web: WebGPU only. Tried on Chrome and Safari on macOS, and on a tablet and a phone.
- The benchmark baseline (`benches/baselines/`) is for one machine and dates from 10 December;
  about twenty entries are more than 10% over it, all within their budgets.

Product:

- One female body. No male or child body, no poses.
- From a sentence to a garment: the sketch format, its plan and its check are in the core
  (`docs/plans/M6.md`); nothing calls a model yet.
- No DXF, no grading rules beyond the body sizes, few 2D drafting tools.

## Toiles waiting

Nobody has yet cut and sewn these and reported. Each is an example in the app; print it at
Italian size 44. What to look at is in `prova-tela.md` (Italian).

| Garment | What to report |
| --- | --- |
| Shirt (`camicia`) | Does the collar turn and the stand close at the neck; does the cuff go on the gathered sleeve; does the hand pass; can the order of the steps be followed |
| Skirt and dress with flounce (`gonna-volant`, `abito-volant`) | Does the ring sew to the edge without pulling; do the pointed ends come clean out of the seam; does it fall in waves as on screen |
| Trousers with fly (`pantaloni-patta`) | Can you get in (the program says "just": the opening of 160 mm is 3 to 6 mm short); can the steps of the fly be followed |
| Dress with facings and side pockets (`abito-tasche`) | Facing and pocket bag: do they lie flat |
| Trousers and skirt with zip and waistband | Zip of 18 cm at the left side (trousers), 25 cm at the centre back (skirt); waistband of 4 cm |
| Jumpsuit (`tuta`) | Can you sit and bend |
| Long dress with sleeves (`abito-lungo`) | Length of the hem, stride, elbow |
| Skirt and bodice (`gonna`, `corpetto`) | The first ones: do the darts and the side seams close |
