# Contributing to Moulage

Thank you for looking. Two kinds of help are wanted equally: people who sew, to cut a printed
pattern in cheap cloth and say what went wrong, and people who write code.

## If you sew

There is no hosted copy of the app yet: build it as the [README](README.md) says, or ask someone who
can. Open one of the examples, choose your size under Body, then Pattern, Print. Cut it in calico,
sew it following the steps on the cover, and open an issue with the "Toile report" template: what
closed, what did not, photographs if you can. No pattern of Moulage has been through this yet, so
every report counts.

## Setup

Follow "Run it in the browser" in the [README](README.md). After that:

```
cargo test -p mou-pattern        # a quick first check that the toolchain works
npm --prefix apps/web test       # unit tests of the interface
```

Many tests of `mou-core`, `mou-sim` and `mou-render` open a GPU device. Without a GPU they are
skipped; with `MOU_REQUIRE_GPU=1` (as the check script sets it) they fail instead.

The tests named `*_no_alloc` count every allocation of their process, and once in a while they also
catch one of the test runner. If one fails by a block or two, run it again: a real allocation fails
every time.

## The checks

One script runs everything the CI runs:

```
node scripts/check.mjs --quick   # fmt, policy, assets, clippy, fast tests, typegen, wasm
node scripts/check.mjs           # everything: add the slow tests, web build, e2e, desktop, bench, golden
node scripts/check.mjs --only=fmt,clippy
```

The first run compiles everything: `--quick` took 27 minutes on a busy laptop limited to four build
jobs, and prints only the name of each step. The `target` folder grows past 7 GB.

The `e2e` step drives an installed Google Chrome; the `desktop` step needs `tauri-cli` (see the README).

Before you open a pull request, at least these must pass:

```
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm --prefix apps/web run build
```

The full test suite takes ten to twenty minutes on a recent laptop; the benchmarks about half an
hour, and they need a quiet machine. Say in the pull request what you ran and what you did not.

## Rules of the code

These are the ones a reviewer will hold you to.

- **A pattern that does not sew is the worst bug**, worse than a missing feature. The reference
  garments in `tests/golden/` must not regress: matching seams within 1 mm.
- **Millimetres everywhere.** `f64` for the 2D geometry of the pattern, `f32` on the GPU.
- **Exact predicates** (the `robust` crate) wherever a cut or an intersection decides a side.
- **Only source data is saved.** Whatever can be computed again is computed again and never
  written to the `.mou.json` file. A change to the file format needs a migration and a word with
  the maintainers first.
- **No geometry in the interface.** `apps/web` sends typed commands to the core and shows the state
  it receives. The TypeScript types in `apps/web/src/generated` are generated from Rust
  (`node scripts/check.mjs --only=typegen`); never write them by hand.
- **No allocation in the frame loop.** Reuse buffers; the `*_no_alloc` tests count.
- **Data-oriented layout**: separate arrays, `u32` indices, generational handles.
- **GPU through wgpu and WGSL only.** Simulation and renderer share one device; cloth positions
  never pass through the CPU to be drawn.
- **`unsafe` only in `mou-render` and `mou-sim`**, each block with a `// SAFETY:` comment.
- **No optimisation without a criterion benchmark** that measures it. The time budgets are in
  `benches/budgets.json`; a benchmark over its budget is a bug.
- **Mesh operations have property tests** (proptest) on the half-edge invariants.
- **New dependencies are rare.** Ask in an issue first. The licence of every crate is checked by
  `scripts/checks/policy.mjs`.
- **Clippy pedantic is on**, with `unwrap_used`, `todo` and `dbg_macro` denied.
- **Words the user reads** exist in English (British spelling) and Italian: `apps/web/src/i18n/`
  for the app, `crates/mou-io/src/lang.rs` and its neighbours for the PDF.
- **The interface is our own.** Few modes, every action with an immediate preview, no dialog where
  dragging will do. Do not copy the layout or the command names of other pattern software.

## How the crates depend on each other

Dependencies go downwards only. A crate may use those below it, never one beside or above.

```
apps/web (React)        apps/desktop (Tauri shell, no mou-* crate)
      |
   mou-wasm             bridge to the browser
      |
   mou-core             engine, commands and undo, incremental scene, file format
      |
      +-- mou-io        PDF export                    -> mou-pattern
      +-- mou-sim       cloth simulation, CPU and GPU -> mou-pattern, mou-mesh
      +-- mou-render    wgpu renderer                 -> mou-math
      +-- mou-pattern   flattening, seams, hems, ...  -> mou-geodesic, mou-mesh, mou-math
      +-- mou-geodesic  shortest paths on the body    -> mou-mesh, mou-math
      +-- mou-mesh      half-edge mesh, cuts, body    -> mou-math
      +-- mou-math      predicates, small maths
```

## Commits and pull requests

- Small commits, one subject each, messages in English: `area: what changed`, lower case, no full
  stop, as in `git log` (`fix:`, `test:`, `docs:`, or the name of the crate or feature).
- A bug fix comes with the test that failed before it.
- One pull request, one subject. Say what a user would notice, and how you checked.
- Do not rewrite the history of a branch others have pulled.

## Language

Code, comments, commit messages, issues and the app are in English. The design notes in
`docs/` (plan, decisions) are in Italian, with an English summary in `docs/STATUS.md`; you do not need them to contribute,
and a translator gives a fair reading. New notes are welcome in English.

## Licence of contributions

Moulage is licensed under **AGPL-3.0-only**, and your contribution is published under it too.
Before a pull request is merged you also agree to the contributor agreement in [CLA.md](CLA.md),
by ticking its box in the pull request.

Why an agreement: you keep the copyright of your work, and Moulage stays free software. The
agreement lets the project also offer a hosted service and commercial licences, and that income
is what pays for the work on Moulage.

Submit only work that is yours. Code copied from other projects, whatever its licence, cannot be
accepted through a pull request: open an issue first.

## Ten good first tasks

Each comes from a limit already written down in the project. Say in an issue that you are taking
one, so two people do not do the same work.

1. **One table of the reference garments.** `tests/golden/README.md` describes the nineteen garments
   section by section, but no table lists them all with their name in the Examples menu.
   Start from: `tests/golden/README.md`, `apps/web/src/core/examples.ts`.
2. **Translate the toile sheet into English.** What to check on each sewn toile is only in
   Italian. Start from: `docs/prova-tela.md`.
3. **A real favicon and app icon.** The page has an empty favicon and the desktop icon is a
   placeholder made by a script; the unused `android` and `ios` icon folders can go.
   Start from: `apps/web/index.html`, `apps/desktop/src-tauri/app-icon.png`.
4. **A benchmark for the waistband.** `pattern/band` has a budget but no benchmark measures it.
   Start from: `benches/budgets.json`, then `benches/benches/pattern_real.rs`.
5. **Run the tests that need a GPU on Linux or Windows.** The CI has none, so it skips them. Run
   `node scripts/check.mjs --only=test` on a machine with a graphics card and report what fails.
   Start from: `scripts/checks/test.mjs`, `crates/mou-sim/tests/gpu_common/mod.rs`.
6. **Run the benchmarks on your machine.** There is one baseline, for one laptop. Report which
   budgets hold on yours. Start from: `benches/baselines/README.md`.
7. **An example opened from a link keeps its name.** Opened from the menu, "Shirt" is saved as
   `shirt.mou.json`; opened with `?example=camicia` in the address it is still `project.mou.json`.
   Two end-to-end tests expect the old name. Start from: `apps/web/src/main.tsx`,
   `apps/web/src/ui/garmentName.ts`, `apps/web/e2e/file.spec.ts`.
8. **Measure a real fabric.** The five fabrics are presets marked "Not measured"; canvas and wool
   fall almost alike. A cantilever bending test with a ruler is enough for a first number.
   Start from: `crates/mou-sim/src/fabric.rs`.
9. **Licence texts for the built app.** `NOTICE` names the third-party code, but a build does not
   yet carry the full licence texts of the crates compiled into it.
   Start from: `NOTICE`, `scripts/checks/policy.mjs`.
10. **Open a project by double click.** The desktop app does not register its file type: the
    double extension `.mou.json` cannot be declared on macOS without claiming every `.json`.
    Start from: `apps/desktop/README.md` ("File commands"), `apps/desktop/src-tauri/tauri.conf.json`.
