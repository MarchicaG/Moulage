# Moulage

Moulage is free, open source software for digital draping: you trace lines on a 3D body and it gives
you the real sewing pattern, with seam allowances, notches and sewing steps, ready to print.
It is written in Rust with wgpu, and runs in the browser and as a desktop app.

**[Try it in your browser](https://marchicag.github.io/Moulage/)**, nothing to install: it needs WebGPU
(a recent Chrome, Edge or Safari). What you draw stays on your computer.

![A shirt on the body, and the pattern sheet Moulage printed for it](docs/images/shirt-and-pattern.jpg)

*The reference shirt at Italian size 44, as the program draws it on the body, and its A0 sheet.*

## What works today

- **From the body to the pattern.** Lines traced on the body (geodesics, snapping to bust, waist,
  hips, centre lines) cut the surface into pieces; each piece is flattened and gets its seams,
  allowances, notches, grainline and hems.
- **Shaping.** Ease, darts, pleats, flare, gathering, elastic, mirrored halves, cascading flounces.
- **What closes a garment.** Zips, buttons and laps, waistbands, facings, fly, side pockets, shirt
  collar with stand, cuffs. The program says whether the garment can be put on, and why not.
- **Printing.** PDF on A4 tiles or A0, with a cover (measurements, fabric to buy, sewing order) in
  English or Italian, and several sizes nested on one sheet.
- **On the body.** The pieces are sewn and draped on the GPU (XPBD in compute shaders), in five
  fabrics, with the garment's own collisions.
- **Sizes.** One female body, Italian sizes 38 to 54 or your own measurements.
- **Files.** A project is a readable `.mou.json`; only source data is saved.
- **Checks.** Twenty-one reference garments in `tests/golden/`; at three sizes each, matching seams
  differ by 0.04 mm at worst.

## What does not work yet

Be warned before you cut good fabric.

- **No pattern has been proven in cloth by a sewer yet.** The seams match in the numbers; nobody
  has reported a toile cut and sewn from these PDFs. The list of toiles waiting is in
  `docs/STATUS.md`. If you sew one, please tell us what happened: it is the most useful
  contribution there is.
- **Platforms.** Developed and used on macOS (Apple silicon) only. The CI builds the app and runs the
  fast tests on Linux and Windows too, but without a GPU: nobody has seen the cloth
  fall there. The desktop app needs macOS 26 or later; on Linux the system webview has no WebGPU.
- **Browsers.** WebGPU is required (recent Chrome, Edge or Safari); there is no WebGL fallback.
- **Cloth.** The fabrics are presets, not measured cloth; canvas and wool fall almost alike, and a
  garment with a flounce hangs a little stiff. After
  many tugs a skirt panel can stay crossed (about 1 time in 100). No linings or layered garments.
- **Garments.** No pressed pleats yet (in progress), no male or child body.
- **Known flaws.** A point at the hip hem of a lengthened bodice; flounce waves not always even.
- **From a sentence to a garment.** The sketch format exists in the core; nothing calls a model yet.
- **No industrial formats** (DXF-AAMA/ASTM), no 2D pattern drafting tools beyond small edits.
- **The design notes are in Italian.** Plan and decisions in `docs/` are in Italian; code,
  comments, commits and the app itself are in English. `docs/STATUS.md` is the English summary.

## Run it in the browser

You need:

- git, and a C compiler and linker for Rust: `xcode-select --install` on macOS, `build-essential`
  on Debian or Ubuntu, the "Desktop development with C++" workload of the
  [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) on Windows;
- Rust through [rustup](https://rustup.rs): the toolchain and the `wasm32-unknown-unknown` target
  are installed by `rust-toolchain.toml` on the first `cargo` command;
- [Node.js](https://nodejs.org) 22.12 or later (an even version), with npm;
- `wasm-bindgen-cli`, exactly the version the workspace uses:
  `cargo install wasm-bindgen-cli --version 0.2.130 --locked` (it compiles for a few minutes);
- `wasm-opt` from [binaryen](https://github.com/WebAssembly/binaryen/releases) on your `PATH`
  (developed with version 133; `brew install binaryen` on macOS). Without it the build only warns,
  and the module is bigger and slower;
- a GPU with Metal, Vulkan or DX12, and a browser with WebGPU. On Linux, Chrome may need it switched
  on in `chrome://flags`;
- about 1 GB of free disk for this build; the full tests need several more.

Then:

```
git clone https://github.com/MarchicaG/Moulage
cd Moulage
npm --prefix apps/web ci
npm --prefix apps/web run build
npm --prefix apps/web run preview
```

Open <http://localhost:4173>. The first build compiles the core to WebAssembly and takes a few
minutes, with nothing printed while it does; `preview` keeps running until you press Ctrl+C. The app
opens with three choices: "Guide me to a skirt" is the shortest way to a first PDF. To start from a
finished garment, open <http://localhost:4173/?example=camicia>.

For development, `npm --prefix apps/web run build:wasm` once (and again after a change to the
Rust code), then `npm --prefix apps/web run dev` and open <http://localhost:5173>.

## Run it as a desktop app

The desktop app is a Tauri 2 shell around the same web build. Besides the tools above:

```
cargo install tauri-cli --version 2.12.4 --locked
cd apps/desktop
cargo tauri build --no-bundle
./src-tauri/target/release/mou-desktop
```

On Windows the program is `src-tauri\target\release\mou-desktop.exe`.

On Linux install the packages listed in `.github/workflows/ci.yml` first. More in
`apps/desktop/README.md`.

## Where things are

| Path | What |
| --- | --- |
| `crates/mou-*` | The core: maths, mesh, geodesics, pattern, simulation, renderer, files, engine |
| `apps/web` | The interface (React and TypeScript); it holds no geometry |
| `apps/desktop` | The Tauri shell |
| `assets/body` | The body, with its sources and licence |
| `tests/golden` | The reference garments |
| `docs/STATUS.md` | State of the work and known limits |
| `docs/PLAN.md`, `docs/DECISIONS.md`, `docs/plans/` | The original design notes (Italian) |

To help, read [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

Moulage is free software under the [GNU Affero General Public License, version 3](LICENSE)
(`AGPL-3.0-only`). If you let others use a changed copy over a network, you must offer them its
source: the app has a "Source code" link for this, whose address is in `apps/web/src/core/source.ts`.

The patterns, garments and project files you make with Moulage are yours: the licence of the
program does not cover them.

Third-party code and data shipped with the app are listed in [NOTICE](NOTICE). The body is CC0.
Contributions are accepted under the agreement in [CLA.md](CLA.md).

## Thanks

The body is derived from the base mesh and morph targets of
[MakeHuman](http://www.makehumancommunity.org), which the MakeHuman team released under CC0.
What was taken and how it was transformed is in `assets/body/SOURCES.md`.
