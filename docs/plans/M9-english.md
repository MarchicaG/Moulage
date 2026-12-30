# M9 — English first, Italian second

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Paths are relative to the repository root.

## 1. Goal and done criterion

English is the language of the product at first run: interface, example names, refusals, sewing steps, printed pattern, desktop shell, default file and PDF titles. Italian is the second language, chosen in the app. Done when:
- all checks of `CLAUDE.md` pass;
- the Italian PDFs of the golden garments keep their pinned bytes (`pdf_bytes`, table untouched);
- the English PDFs are pinned and contain no Italian word;
- switching language on screen gives the same text as a fresh start in that language;
- the review of the English sewing text against the glossary finds nothing serious.

## 2. Decisions (to copy into `docs/DECISIONS.md`)

1. **Rust: one function per sentence, `match lang` inside.** `Lang { En, It }` lives in `mou-io` (lowest crate with user text; `mou-pattern` has none). No catalog keyed by strings, no new dependency. A sentence function takes typed facts (a length, a place enum, a count) and each arm writes the whole sentence in its own word order. `match` on `Lang` is always exhaustive and never has `_ =>`, so a missing translation does not compile. Fixed words are `&'static str`.
2. **No word-by-word assembly.** A fragment is allowed only as a whole phrase with a named role (`place::at(p, lang)` gives "at the centre back" / "al centro dietro"), never a bare noun the caller glues an article to. Plurals: both languages have two forms, so `pick(n, one, many)` inside the arm is enough. Numbers: one formatter per unit, decimal point in English and comma in Italian. Lists: `list(items, lang)` ("A, B and C" / "A, B e C").
3. **Core.** `Engine` holds `lang`, set by `Command::SetLanguage` (not an edit, not undoable, not in the document). It is an input of the graph nodes that name derived pieces and of the print. Those names are written by functions of `mou-io`, so table and PDF say the same. No allocation per frame: names are rewritten into their existing buffers only when the language or the garment changes.
4. **TypeScript.** `apps/web/src/i18n/`: one folder per language, one file per area, composed in `index.ts`. `type Strings = typeof it`; `en: Strings`. A missing or extra key, or a different function signature, fails `tsc`. Entries with a plural, a number or a place are functions with typed arguments; plain `{n}` templates stay. `strings` is a live binding read at call time; `setLanguage` swaps it and remounts the React root. No module outside `i18n/` holds user text or captures `strings` at module level.
5. **Where the language lives.** App preference `localStorage['moulage.lang.v1']` (`'en' | 'it'`), the same in the desktop webview. Absent means English, whatever the browser says. `?lang=it` overrides for one visit (links, tests). The app sends `setLanguage` before the first update. Not in `.mou`: language is presentation, not source data, and a file made in Italian must print in English for an English reader.
6. **Text the user typed stays as typed:** garment title, piece names, file names. Defaults come from the catalog at the moment they are written ("Pattern", `project.mou.json`).
7. **Names stored in examples and goldens.** File bytes do not change. A closed table of the names the product itself wrote (`Davanti`, `Dietro`, `Manica`, …) maps each to both languages. A stored name that equals one entry exactly, in either language, is shown in the current language on screen and in the PDF. Anything else is shown as stored. The core sends `PieceView.label` only when it differs from `name`; the name field edits `name` and sends `setPieceName` only if the text changed. A test scans every example and golden document and fails on a name missing from the table. Example ids (`gonna`, `corpetto-manica`) stay as ids; `?example=` is accepted beside `?esempio=`.
8. **Units.** cm and mm, metric only, in both languages. Fabric in metres.
9. **Sizes need a note.** 38-54 are Italian sizes: IT 44 is not EU 44, and a reader who takes one for the other cuts two sizes off. English text says "Size IT 44" everywhere; the cover and the size chips show bust, waist and hips of that size in cm from the size table. No conversion to UK or US numbers: they differ by brand. Italian text stays "Taglia 44".
10. **British usage** (zip, centre, tack, toile, selvedge, trousers). Reason: the product is metric and prints on A4 and A0, which is where British terms are read; the code already writes "centre" and "metres". US wording with Letter paper is a later `Lang` variant.
11. **Tests.** Italian checks stay as they are and run with Italian set once per suite; see T10 and T12. `pdf_bytes`: the pinned table stays Italian and untouched through the whole milestone; that proves the Italian text moved byte for byte. A second table `PINNED_EN` is written once at T12.
12. **Docs.** To English: `README.md`, `apps/desktop/README.md`, `tests/golden/README.md`, `docs/fuzzing.md`. Unchanged: `CLAUDE.md`, `docs/PLAN.md`, `PROGRESS`, `DECISIONS`, plans, reviews, `docs/prova-*.md` (working notes and test sheets the user reads in Italian).

## 3. Interfaces

```rust
// crates/mou-io/src/lang.rs  (re-exported by mou-core)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang { En, It }
impl Lang { pub const fn code(self) -> &'static str; /* "en-GB" | "it": PDF /Lang, <html lang> */ }
pub fn cm(mm: f64, lang: Lang) -> String;       // "4.5 cm" | "4,5 cm"   (was band::cm_text)
pub fn mm(mm: f64, lang: Lang) -> String;       // "12.5" | "12,5"       (was text::mm_text)
pub fn metres(mm: f64, lang: Lang) -> String;   // "1.4 m" | "1,4 m"     (was pdf::metres_text)
pub fn write_cm(out: &mut String, mm: f64, lang: Lang);   // reused buffer, for the views
pub fn pick<T>(n: usize, one: T, many: T) -> T;
pub fn list(items: &[&str], lang: Lang) -> String;
pub fn shown_name(stored: &str, lang: Lang) -> Option<&'static str>;   // decision 7
pub const PENDING: Lang = Lang::It;   // migration marker; deleted by T12, so a leftover does not compile

// crates/mou-io/src/pdf.rs
pub struct PrintMeta<'a> { pub lang: Lang, /* … as today */ }
// crates/mou-core/src/command.rs — JSON {"type":"setLanguage","lang":"en"}
Command::SetLanguage { lang: Lang }
```

```ts
// apps/web/src/i18n/index.ts   (apps/web/src/strings.ts re-exports `strings`, so imports stay)
import type { Lang } from '../generated';
export type Strings = typeof it;
export let strings: Strings;
export function setLanguage(lang: Lang): void;   // swaps strings, <html lang>, tells the core, remounts
export function storedLanguage(): Lang;          // ?lang=, then localStorage, then 'en'
export const fmt: { cm(mm: number): string; num(x: number, digits?: number): string; parse(text: string): number | null };
```

`fmt.parse` accepts comma and point in both languages. `Lang` is generated from Rust like every other type. Verify in T1: if `mou-io` has no `serde`/`ts-rs`, the wire enum is declared in `mou-core` and converted.

## 4. Glossary, Italian to English (British)

Binding for every task. A term not listed is added here before it is used.

- **Pattern and paper:** cartamodello: pattern; pezzo: pattern piece; foglio: sheet; A4 da unire: A4 sheets to tape together; A0 copisteria: A0 for the copy shop; quadrato di prova: test square; linea di taglio: cutting line; linea di cucitura: seam line; margine di cucitura: seam allowance; tacca: notch; drittofilo: grainline; sbieco: bias; cimosa: selvedge.
- **Cutting:** tagliare 1: cut 1; tagliare 1 sulla piega: cut 1 on the fold; tagliare 2, uno in specchio: cut 1 pair (2 mirrored); piega: fold; tessuto, stoffa: fabric; altezza del tessuto, "alto 140 cm": fabric width, "140 cm wide"; margine per il lavaggio: allowance for shrinkage; tela adesiva: fusible interfacing; rinforzo (del cinturino): interfacing; fodera: lining; prova in tela: toile.
- **Body and garment:** manichino: dress form; taglia: size; su misura: made to measure; seno: bust; sottoseno: underbust; vita: waist; fianchi: hips; spalle: shoulders; cavallo: rise; davanti, dietro: front, back; centro davanti, centro dietro: centre front, centre back; fianco, lato: side; scollo: neckline; giromanica: armhole; manica: sleeve; colmo della manica: sleeve head; orlo: hem; bordo: edge.
- **Parts:** pince: dart; cinturino: waistband; paramontura: facing; paramontura scollo: neck facing; paramontura davanti (abbottonatura): button facing; cerniera: zip; patta: fly; finta: fly facing; controfinta: fly guard; cucitura a J: J-stitch; spacco: slit; sacco tasca: pocket bag; tasca nella cucitura: in-seam pocket; bottone, asola: button, buttonhole; sormonto: overlap; apertura: opening; volant: flounce; colletto: collar; colletto da camicia: shirt collar; listino: collar stand; polsino: cuff; altezza del polsino: depth of the cuff; gancetto: hook; rifinire in sbieco, "Sbieco": "Bias".
- **Sewing:** cucitura: seam; cucire: sew; appuntare: pin; imbastire: tack; arricciare: gather; molleggiare: ease in; agio: ease; aderente: close-fitting; diritto contro diritto: right sides together; diritto, rovescio: right side, wrong side; stirare: press; stirare i margini aperti: press the seam allowances open; intagliare: clip; rifilare: trim; rifinire i bordi: neaten the edges; impuntura, cucire dal dritto: topstitch; ribattere il margine sulla paramontura: understitch; fermare: secure with a few backstitches; orlino arrotolato: rolled hem.
- **Garments:** gonna: skirt; gonna a ruota: circle skirt; corpetto: bodice; abito: dress; abito chemisier: shirt dress; abito monospalla: one-shoulder dress; camicetta: blouse; pantaloni: trousers; tuta: jumpsuit; manica a sbuffo: puff sleeve; manica lunga: long sleeve.

Traps:
- "fianco" is side, "fianchi" is hips.
- "dritto" is straight or right side by context.
- "piega" is the fold of the fabric here, never "pleat".
- "altezza" of fabric is its width.
- "molleggiare" and "agio" are both "ease": write "ease in" for the first.
- "volant" is a flounce (cut as a ring), not a ruffle (gathered strip).

## 5. Tasks

Each task ends with `cargo fmt`, clippy, tests, wasm build, and the Italian `pdf_bytes` table unchanged.

**T1 — Scaffolding, both sides.** Owner `core`: the design is fixed here, the work is plumbing, but it freezes signatures for everyone. About one hour.
- Rust files: new `crates/mou-io/src/lang.rs`; `crates/mou-io/src/lib.rs`; `pdf/text.rs` (`mm_text`, `legible` and `NAMELESS` take `lang`: "con" becomes "with"); `pdf/band.rs` (`cm_text` only); `pdf/place.rs` and `zip::for_sizes` (signatures gain `lang`, bodies wait); `pdf.rs` (`PrintMeta.lang`, PDF `/Lang`); `crates/mou-core/src/{command.rs,engine.rs,lib.rs}`; the 23 `PrintMeta {` literals in `mou-core` and `mou-io` tests get `lang: Lang::It`; generated `apps/web/src/generated/{Lang.ts,Command.ts,index.ts}`.
- Converted page: the pattern sheet in `pdf.rs` (`copies_text`, `GRAIN_WORD`, the word of the opening mark, `gather_text`, `sheet_label_text`, `paper_name`).
- Web files: new `apps/web/src/i18n/index.ts`, `i18n/it/*.ts` (the object of `strings.ts` moved unchanged, split by area), `i18n/en/*.ts` (each `{ ...it.area, … }` for now), `strings.ts` (re-export), `main.tsx` (send `setLanguage`).
- Converted screen: top bar, modes and views, body panel (sections `mode`, `view`, `viewTitle`, `sizes`, `measurements`, `measurement`).
- Defaults stay Italian until T12 (`Engine` starts with `Lang::It`, `storedLanguage()` returns `'it'` unless `?lang=en`), so no existing test changes.
- Call sites not yet converted pass `lang::PENDING`.
- Tests: unit tests of `cm`, `mm`, `metres`, `pick`, `list` in both languages; a `mou-io` test that the sheet page of one garment says "Cut 1 on the fold" and "grainline" in English and nothing Italian; command JSON round trip; a Vitest that the converted sections differ between languages and `fmt` prints "4.5" and "4,5".
- Acceptance: the app opened with `?lang=en` shows the converted screen in English; Italian `pdf_bytes` unchanged.

After T1, T2 to T11 run in parallel. They share no file.

**What T1 left (read before T2-T10).**
- Every function of `pdf.rs` and `pdf/*.rs` that writes text already has the language: `meta.lang` where there is a `meta`, else `lang` as the last parameter. There is no `PENDING`. A parameter still called `_lang` marks a function whose text is not translated; one called `lang` may still have Italian in it.
- `mou-io` has neither `serde` nor `ts-rs`: the wire enum is `mou_core::Lang`, converted by `to_print()`.
- `pdf/place.rs` has no text: nothing to do there. `pdf/centre.rs` is done.
- Shared words are done in `pdf/zip.rs`: `ZipPlace::sides`, `whole_on`, `sizes_text`, `at_sizes`, `for_sizes`, `by_sizes`, `and`. Sentences of other files are matched against two of them: the English of `zip::size_step` must use `whole_on(side, lang)` and say "on the left", because `pocket::round_step` looks for both; the ends of a facing must say "on the left ..., on the right ...", because `facing::Room::say` breaks the line at ", on ".
- `band::steps` finds the word "oltre" in what it gives to `ends_text`: T4 replaces the search with a flag.
- The Italian PDF has no `/Lang`, which would change its pinned bytes.
- `i18n/index.ts`, `i18n/{en,it}/index.ts`, `strings.ts` and `main.tsx` are complete. T7: `en/{closures,lines,pieces,pattern,examples,pills,errors}.ts`. T8: `{en,it}/{file,print,entry,ready,recipes,table}.ts`, read as `strings.file` and so on (`recipes` and not `guide`, which is the key of the pills). T9: `i18n/pref.ts` exists, with `storedLanguage`; it adds the writing of the choice and calls `setLanguage`.

**T2 — Cover and order of sewing.** Owner `sviluppatore`: 3,600 lines, sentences assembled from many facts, pagination depends on text length.
- Files: `crates/mou-io/src/pdf.rs` only; new `crates/mou-io/tests/pdf_en.rs`.
- Acceptance: no `PENDING` left in the file; English cover of every golden garment at 44 checked sentence by sentence in the new test; same number of pattern sheets in both languages.

**T3 — Zip, slit, fly.** Owner `sviluppatore`: closures decide whether the garment can be put on, and place and level phrases combine.
- Files: `pdf/zip.rs`, `pdf/slit.rs`, `pdf/fly.rs`; new `crates/mou-core/tests/zip_pdf_en.rs`.
- `fly.rs` only after the fly branch is on `main`.

**T4 — Waistband, borders, way in, places.** Owner `sviluppatore`: `band.rs` is 1,700 lines and `place.rs` is used by every other module.
- Files: `pdf/band.rs`, `pdf/edging.rs`, `pdf/entry.rs`, `pdf/place.rs`, `pdf/centre.rs`; new `crates/mou-core/tests/band_pdf_en.rs`.
- Do `place.rs` first and report when it is in.

**T5 — Facings, button laps, pockets.** Owner `sviluppatore`: three modules of the same shape, cause and pattern known from T2-T4.
- Files: `pdf/facing.rs`, `pdf/lap.rs`, `pdf/pocket.rs`; new `crates/mou-io/tests/facing_pdf_en.rs`.

**T6 — Core names and labels.** Owner `core`: graph inputs and a view field, few lines but incremental.
- Files: `crates/mou-core/src/scene/{bands,facings,laps,pockets,fly}.rs`, `engine.rs` (size label "Size IT 44", "Sizes IT 38-44", default title), `update.rs` (`PieceView.label`), `crates/mou-io/src/lang.rs` (name functions and the table of decision 7); new `crates/mou-core/tests/language.rs`.
- Tests: `SetLanguage` changes the names of derived pieces in the next update and dirties nothing else; the scan of examples and goldens against the table; a document saved after a language switch has the same bytes; no allocation in a frame after the switch (extend `export_no_alloc` style).

**T7 — Catalog, areas from `strings.ts`.** Owner `sviluppatore`: translation with the glossary, typed by the compiler.
- Files: `apps/web/src/i18n/en/*.ts` for the areas created by T1 (closures, lines, pieces, pattern, examples, guide pills, errors); `i18n/it/*.ts` only where a template becomes a function.
- Acceptance: no `...it` spread left in those files.

**T8 — Scattered texts into the catalog.** Owner `sviluppatore`: about 20 files with sentences built in code, some with gender agreement.
- Files: `apps/web/src/ui/{fileLogic,fileSession,entryLogic,printLogic,patternLogic,readyLogic,guideRecipes,wornLogic,facingLogic,linesLogic}.ts`, `input/tablePointer.ts`, the components with literals (`BandRow`, `EaseControl`, `EdgeReadout`, `FileMenu`, `FormSwitch`, `Guide`, `LinesBar`, `PatternTable`, `PiecesBar`, `PrintBar`, `ReadyLine`, `SewCentre`, `ZipRow`); new `i18n/{en,it}/{file,print,entry,ready,guide,table}.ts`.
- Acceptance: a search for accented letters and Italian words outside `i18n/` and tests finds nothing.

**T9 — Switch, preference, desktop, names.** Owner `sviluppatore`: standard UI, one delicate point (remount without losing work).
- Files: new `apps/web/src/i18n/pref.ts`; `App.tsx`, `ui/TopBar.tsx` (two-state switch "EN | IT", no dialog), `index.html`, `core/download.ts`, `core/examples.ts` (`?example=`), `ui/PieceChips.tsx` and the name field (show `label`, send only a changed name), `input/units.ts`; `apps/desktop/src-tauri/src/{files.rs,main.rs}` (the shell returns the kind and the name; the sentence comes from the web catalog; dialog titles arrive as arguments).
- Tests: switch equals fresh render (Vitest, fake client); undo history survives the switch; desktop file errors in both languages.

**T10 — Test harness in two languages.** Owner `sviluppatore`: configuration, cause known.
- Files: `apps/web/playwright.config.ts`, `apps/web/e2e/helpers.ts` (the existing 37 specs run with Italian set once, unchanged), Vitest setup file (Italian for the existing unit tests), new `apps/web/e2e/english/{smoke,firstGarment,print,language}.spec.ts`, new `crates/mou-core/tests/common/lang.rs` (`italian(&mut Engine)`).
- Verify first how the two runners are configured today.

**T11 — Public docs in English.** Owner `sviluppatore`: translation, no code.
- Files: `README.md`, `apps/desktop/README.md`, `tests/golden/README.md`, `docs/fuzzing.md`.

**T12 — Flip to English and pin.** Owner `core`: touches every suite at once; must not hide a regression behind a rewritten table. After T2 to T10.
- Remove `lang::PENDING` and every `...it` spread.
- `Engine` and `storedLanguage()` default to English.
- Rust tests that check Italian sentences call `common::lang::italian` (found by running them; no assertion is rewritten).
- `pdf_bytes.rs`: Italian table untouched, new `PINNED_EN`.
- New tests: no Italian word in any English PDF of examples and goldens; the cutting lines of every golden are the same in both languages; every catalog leaf differs between languages except an allow-list.
- English and Italian PDFs of the reference garments in `out/prove/M9/`, one line in `docs/PROGRESS.md` under "Prove in tela da fare".
- Entries in `docs/DECISIONS.md`.

**T13 — Review.** Agent `revisore`: every English sentence of the cover and of the sewing steps against the glossary and against the Italian meaning, garment by garment; fixes, then again until nothing serious is left.

## 6. Order, and what waits

T1 → (T2, T3, T4, T5, T6, T7, T8, T9, T10, T11 together) → T12 → T13.
- Branch M9 from `main` after the fly work (`patta-fine-29`) is merged: it changes `pdf/fly.rs`, `scene/fly.rs` and the `fly` strings.
- A cross-module text function found without `lang` after T1: its owner adds the parameter last and says so in the report.

Flounce (`docs/plans/M8-volant.md`):
- Can go on now: geometry of the rings, data and command, mesh, simulation, probes.
- Must wait for T1 and then be written in both languages at once: the chip and its sentences, the refusals, the piece name "Volant, tagliare N" (in `mou-io`, "Flounce, cut N"), the steps of "Come si cuce".

## 7. Risks and decisions for the user

Risks:
- **Wrong sewing terms make a garment that cannot be sewn.** The glossary and T13 are the automatic guard. The real one is a person who sews reading the English PDFs of `out/prove/M9/`.
- **English text has other lengths.** Names on pieces, the grain word and the cover may place or paginate differently. T2 checks the sheet count, T12 the cutting lines. A cover that gains a page is accepted; a piece that moves is a bug.
- **Italian left behind in an English print** from a forgotten arm. Guard: `PENDING` removed, the scan of T12.
- **Module-level captures of `strings`** would stay in the old language after a switch. Guard: the test "switch equals fresh render" of T9.
- **T1 is sized without having opened every PDF module.** If the cross-module text functions are many more than `place.rs` and the helpers named, T1 freezes only those and the rest follows the rule of section 6.

Decisions taken here, cheap to change later, to confirm when convenient:
- British rather than American wording.
- English at first run even in an Italian browser.
- "IT" before the size in English.
- A stored name equal to a built-in one is shown translated, also when the user typed exactly that word.

The decision that would have been costly later is taken: the file field of the flounce is `flounces`, named before it reached `main`.

No change of file format, licence or dependency in this plan.
