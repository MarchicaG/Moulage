# Piano di lavoro — Autocollisione tela–tela

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Redatto il 2026-12-09 dall'architetto. Fonti: `docs/PLAN.md` ("Simulazione del tessuto", "Budget di performance", "Rischi"), `CLAUDE.md`, `docs/plans/M4.md`, `docs/plans/M4-note.md` ("Da T20b", "Da T20c", "Da T19b", "Corpetto 54", "Da T28"), `docs/DECISIONS.md` (D60–D103), codice al commit 1a18ee7.
Percorsi relativi alla root. I task si citano come `AC-Txx`; le note tra i task vanno in `docs/plans/autocollisione-note.md`.

**Cosa è stima.** Piano scritto leggendo, senza eseguire nulla. Sono stime: i costi delle passate nuove, i tempi in Chrome, il numero di candidati per vertice, il margine, la memoria. Ogni stima che regge una decisione ha una sonda (T03, T08) con regola d'arresto.

## 1. Obiettivo e criterio di chiusura

**Dal piano.** "Autocollisione e più strati: fase successiva, con hash spaziale su GPU"; nei rischi: "autocollisione dopo, con collisione continua". Qui entra solo l'autocollisione di un capo a uno strato.

**Cosa vede l'utente.** Sull'Abito e sulla Gonna a ruota davanti e dietro non si attraversano più al fianco, né le due metà del dietro al centro: sparisce la fascia scura di rovescio (`out/prove/M4-b/schermate/fermo-abito.png`).

**Criterio operativo.** Chiuso quando:
1. `MOU_E2E_PORT=4174 MOU_REQUIRE_GPU=1 node scripts/check.mjs --strict` esce con 0 su macOS.
2. **Zero coppie di triangoli che si attraversano** (predicati esatti, coppie con un vertice saldato escluse) a riposo, sulla GPU, sui cinque golden a specchio a 38, 44, 54 e su `abito` 42 e 44 con forma 1 e agio 5.
3. Criterio 2 della M4 invariato (coppie ≤ 1 mm, media ≤ 0,2; pelle ≥ 0,5 mm; ordito ≤ 2% in Tela; nessun NaN; stessi byte due volte), regole 5 e 7 nei golden, Seta e Jersey come D99.
4. `abito` 44 da "Addosso" a fermo in meno di 5 s; `gpu/sim` < 8 ms; in Chrome il 95% dei frame entro 17,5 ms.
5. A riposo zero passate e zero allocazioni; soglie di D101 rimisurate.
6. PDF golden agli stessi byte; un file salvato resta uguale.
7. Build in `out/prove/autocollisione/`, guida aggiornata, revisione mirata senza problemi gravi.

**Fuori, dichiarato:** più strati (fodera, giacca); sgrovigliare un capo già incrociato; collisione continua vera; spigolo–spigolo (salvo variante V3); attrito tela–tela misurato.

## 2. Stato di partenza (verificato nel codice)

- Sotto-passo: `predict` → `strain` per colore → `bend` + `apply` → `links` → `bands` → `collide` × 2 → `velocity` (`mou-sim/src/gpu/solver.rs`, `cpu::substep_tuned`). Abito 44: 5.401 vertici, 9.958 triangoli, 17 dispatch a sotto-passo, 30 sotto-passi.
- `Uniforms` è piena (64 byte). `Reading` di `sim.rest` è piena (4 parole). `RestVertex.pad` è libero.
- `delta` e `apply.wgsl` esistono e sono liberi dopo `bands`.
- Il conto degli incroci esiste solo come sonda in `f32` (`mou-core/tests/dress_side.rs`; `tests/common/crossings.rs` sul ramo `m4-t20c`, non unito).
- Misurato (T20b, T20c): nella posa nessun incrocio su abito 42 / 44; il primo al passo 21 / 31, durante la crescita; a riposo 67 + 46 triangoli per fianco e 49 + 48 al centro dietro. Con le cerniere sulle cuciture lo scambio avviene una maglia più in là.
- wgpu 30.0.2; nessuna atomica negli shader di oggi.

## 3. Decisioni (AC-D1–AC-D11 = D124–D134 in `docs/DECISIONS.md`)

- **AC-D1 Contatto vertice–triangolo, raccolto per vertice.** Ogni vertice è un punto contro i triangoli vicini dell'altro lembo: si sposta solo il punto, con la sua quota `w_p / (w_p + Σ b_i² w_i)`; il triangolo riceve la sua parte dai propri vertici, che sono punti a loro volta. Una passata `touch` scrive `delta`, `apply.wgsl` lo somma. Posto: dopo `bands`, prima della pelle, che resta l'ultima parola (criterio 2). Scartato in partenza: sfere sui vertici (a 15 mm di lato terrebbero gli strati a 10–15 mm). Varianti solo se T03 le chiede: V2 reazione sul triangolo (delta in virgola fissa con atomiche), V3 spigolo–spigolo.
- **AC-D2 Il lato si prende da lontano e si ricorda.** Una coppia entra nella lista quando è entro il raggio (spessore più margine): lì il segno di `(p − a)·n` è sicuro e diventa un bit della voce. Al rinnovo, una coppia già in lista tiene il suo bit. Per D60 la posa è il riferimento: il capo nasce sul corpo senza incroci. **Nessuno sgrovigliamento:** tra cucitura e incrocio i due teli hanno normali opposte e affacciate, come una piega lecita sulla cucitura; solo un'analisi globale li distingue. Un incrocio sfuggito resta fino a "Rimetti addosso". Scostamento dal PLAN: niente collisione continua.
- **AC-D3 Spessore e attrito.** `TOUCH_THICKNESS_MM` = 2,0 tra le superfici medie, costante propria. Attrito di Coulomb sulle posizioni (come `collide.wgsl`) sullo spostamento relativo tra punto e punto di contatto; coefficiente `Fabric::friction`, nessun campo nuovo nei preset.
- **AC-D4 Esclusioni.** I vertici uniti da un link con riposo finale 0 (cuciture, labbri e gambe di pince, gemelli) formano classi saldate; i cordoni no. Un triangolo è escluso per un vertice se ha un corner nella sua classe o nel primo anello della classe (`SKIP_RINGS` = 1; 2 è una leva di T03). Lista statica per vertice, ordinata.
- **AC-D5 Fase larga.** Hash spaziale sulla GPU: ogni triangolo in una cella per baricentro, tabella a potenza di due ≥ 2 × triangoli, cella = raggio + raggio massimo di un triangolo (dalla carta × 1,25). Rifatto ogni `TOUCH_REFRESH` sotto-passi (partenza 30: una volta a passo). Per vertice i `TOUCH_SLOTS` = 16 triangoli più vicini entro `TOUCH_REACH_MM` (partenza 12: spessore + 10; lo fissa T03).
- **AC-D6 Dati.** SoA, tutti `u32`: `cells` (tabella + 1, atomiche), `cell_items` (un triangolo ciascuno), `near` (16 per vertice: indice del triangolo, bit 31 = lato, `u32::MAX` = vuoto), `skip_offsets` / `skip_entries` (CSR). Blocco uniforme `Touch` di 32 byte, scritto quando cambia il tessuto. Capacità che cresce soltanto; nessun buffer né bind group nel frame.
- **AC-D7 Determinismo.** Le atomiche fanno solo conti interi (`atomicAdd`, `atomicLoad`, `atomicStore`; mai compare-exchange). L'ordine dentro una cella non è determinato: i candidati si scelgono e si ordinano per (distanza, indice), quindi lista e somme sono le stesse a ogni esecuzione. L'oracolo CPU usa la stessa regola, non lo stesso hash.
- **AC-D8 Costo ammesso.** 19 dispatch a sotto-passo più 7 a rinnovo. Regola d'arresto in T08.
- **AC-D9 Criterio.** Zero coppie incrociate, contate con `robust::orient3d` su posizioni `f32` portate esatte in `f64`.
- **AC-D10 Sempre acceso.** Costante `DRAPE_TOUCH`; nessun interruttore nella UI, nulla nel file. Solo i test lo spengono.
- **AC-D11 Ascella (sostituisce D96 ritirata).** Tappa D, indipendente: nella seconda passata della pelle, un vertice già spinto da un'altra parete (`n₁·n₂ < WEDGE_COS` = 0,9, fissato in T19b) riceve la correzione `λ₁n₁ + λ₂n₂` che soddisfa le due insieme; se il sistema è quasi singolare o un λ è negativo, la passata di oggi. Nessun dispatch in più.

## 4. Tipi e firme principali

- `mou-sim/src/cross.rs`: `pub fn weld_classes(vertex_count: usize, links: &[Link], out: &mut Vec<u32>)`; `pub struct CrossWork`; `pub struct Crossings { pub pairs: u32, pub first: Option<[u32; 2]> }`; `pub fn crossings(positions: &[[f32; 4]], indices: &[u32], weld: &[u32], work: &mut CrossWork) -> Crossings`.
- `mou-sim/src/touch.rs`: `pub const TOUCH_SLOTS: usize = 16`; `pub const TOUCH_NONE: u32 = u32::MAX`; `pub const TOUCH_BACK: u32 = 1 << 31`; `pub struct TouchUniforms { thickness, friction, reach, cell: f32, mask, slots: u32, pad: [u32; 2] }` (32 byte, `Pod`); `pub struct Near` (righe da 16 `u32`); `pub fn refresh(near: &mut Near, state: &State, cloth: &Cloth<'_>, skip: Csr<'_>, u: &TouchUniforms)`; `pub fn touch(state: &mut State, cloth: &Cloth<'_>, near: &Near, u: &Uniforms, t: &TouchUniforms)`; `pub fn substep(...)` = `cpu::substep` con `touch` tra `bands` e `collide`. `cpu::substep` non cambia di un bit.
- `mou-sim/src/pack.rs`: `Garment::touch_skip_offsets`, `touch_skip_entries`; `Buffer::{Cells, CellItems, Near, SkipOffsets, SkipEntries}`; `PASSES` con `cells.count`, `cells.fill`, `near`, `touch`.
- `mou-sim/src/gpu/near.rs`: `NearPass::new(device)`, `bind(...)`, `encode(&self, pass: &mut wgpu::ComputePass<'_>, bindings: &NearBindings)`.
- `mou-sim/src/gpu/solver.rs`: `Passes { substeps, link_passes, touch_refresh: u32 }` (0 = spento); `Plan::dispatches_per_substep` e `dispatches_per_step`.

## 5. Regole comuni

Valgono le regole di `docs/plans/M4.md` §5. In più:
1. **Spento = oggi al bit.** Con `touch_refresh = 0` solver CPU e GPU danno i byte di oggi; le impronte attese non si toccano.
2. **Sonda prima degli shader.** Variante, raggio, anelli e slot si fissano in T03 sull'oracolo. Esito negativo: ripiego scritto, le soglie non si ritarano.
3. Passate nuove con la loro timestamp query: `sim.near` (rinnovo); `touch` sta dentro `sim.solve`.
4. Nessun `unsafe`.

## 6. Tappe e task

| Tappa | Cosa si ottiene | Task |
| --- | --- | --- |
| **A — Sonda su CPU** | Si sa se il metodo tiene i teli separati senza rompere cuciture e riposo | T00–T03 |
| **B — Sulla GPU** | Il prodotto non incrocia più, nei tempi | T04–T08 |
| **C — Chiusura** | Golden, schermate, guida, revisione | T09–T11 |
| **D — Ascella** | Il corpetto 46 / 52 dice "fermo" quando è fermo | T12–T13 |

| Task | Tappa | File | Fatto quando | Dipende da |
| --- | --- | --- | --- | --- |
| T00 Preparazione | A | AC-D1–AC-D11, `autocollisione-note.md`, id dei budget | `policy` verde | — |
| T01 Contatore esatto degli incroci | A | `mou-sim/src/cross.rs`, `mou-sim/tests/cross.rs` | proptest: simmetrico, invariante per traslazione, uguale alla forza bruta su 10.000 coppie; casi a mano (di taglio, per un vertice, complanari); abito 42 / 44 di oggi: conti scritti in nota accanto a quelli di T20b / T20c; zero allocazioni a regime | T00 |
| T02 Oracolo del contatto su CPU | A | `mou-sim/src/touch.rs`, `mou-sim/tests/{cpu_touch.rs,cpu_touch_no_alloc.rs}` | due teli impilati: a riposo, mai sotto 0,9 × spessore, zero incroci; telo su telo inclinato: fermo sotto l'angolo d'attrito, scivola sopra; striscia piegata a U; "libro" (due teli cuciti su un lato con ventaglio che cresce): incroci > 0 senza, 0 con; telo spinto a 1 m/s contro un altro: non passa; spento = byte di oggi; 10.000 passi senza NaN | T00 |
| T03 Sonda sul capo vero | A | `mou-core/tests/touch_probe.rs` (`--ignored`), `tests/common/sim_probe.rs`, nota | tabella e scelte scritte (regole A1–A5 sotto) | T01, T02 |
| T04 Esclusioni nell'impacchettamento | B | `mou-sim/src/{pack.rs,sew.rs}`, `mou-core/src/scene/drape.rs` | proptest: lista ordinata, simmetrica, contiene classe e anello; array di oggi agli stessi byte; ≤ 8 buffer per passata; regola 2 della M4 estesa; `sim/pack_25k` e `scene/drape_build_abito` nel budget | T03 |
| T05 Hash e candidati sulla GPU | B | `shaders/{cells.wgsl,near.wgsl}`, `mou-sim/src/gpu/near.rs`, `tests/gpu_near.rs`, `wgsl_valid.rs` | **primo commit:** uno shader con `atomicAdd` validato da naga, eseguito su Metal e compilato da Tint in Chrome (se cade: torna all'architetto). Poi: righe di `near` uguali alla CPU al bit su teli, libro e posa dell'abito; stessi byte in 10 esecuzioni; tabella minuscola (collisioni di hash): stesso esito; oltre 16 candidati restano i più vicini. `gpu/sim_near_50k` | T04 |
| T06 Passata `touch` | B | `shaders/touch.wgsl`, `mou-sim/src/gpu/solver.rs`, `tests/gpu_touch.rs` | GPU = CPU entro 0,001 mm dopo 10 sotto-passi sui quattro casi di T02; stessi byte due volte; `gpu_solver_no_alloc` verde | T04 (in parallelo a T05: file diversi) |
| T07 Stato GPU, encoder, scena | B | `mou-sim/src/gpu/state.rs`, `mou-core/src/{app.rs,scene/drape.rs}` | capo nuovo o "Rimetti addosso": `near` vuoto; risveglio: `near` tenuto; a riposo zero passate; `tooBig` copre i buffer nuovi; `check_limits` aggiornato; frame a regime senza buffer né bind group | T05, T06 |
| T08 Misura e soglie | B | `benches/`, `examples/headless.rs`, `apps/web/e2e/fallMeasure.spec.ts`, `app_cloth_no_alloc.rs` | tabella nativo e Chrome in nota; regola d'arresto sotto; soglie di D101 rimisurate e scritte | T07 |
| T09 Golden di caduta | C | `mou-core/tests/drape_golden.rs` | criteri 2 e 3; conto degli incroci stampato per ogni caso; nove taglie del corpetto: passi scritti | T07 |
| T10 Schermate, guida, build | C | `out/prove/autocollisione/`, `docs/prova-addosso.md`, immagini di riferimento, `docs/PROGRESS.md` | `fermo-abito.png` rifatta e guardata dal coordinamento; pixel di rovescio visti di fronte prima e dopo, scritti; difetto noto tolto dalla guida, limiti di §9 aggiunti | T09 |
| T11 Chiusura | C | — | criteri 1–7; revisione `docs/reviews/autocollisione-1.md` | T08, T10 |
| T12 Sonda: due pareti insieme | D | ramo locale; `cpu.rs` (`collide`), `tests/cpu_crease.rs`, `mou-core/tests/bodice_rest.rs` | regole B1–B4 sotto, tabella in nota | T11 |
| T13 Due pareti sulla GPU (solo se T12 passa) | D | `shaders/collide.wgsl`, `gpu/solver.rs`, `drape_golden.rs` | parità a tolleranze invariate; nove taglie ≤ 300 passi; controllo completo verde | T12 |

**Regole d'arresto di T03** (oracolo CPU, configurazione del prodotto: 15 mm, 30 sotto-passi, cuciture una volta, `SdfHalf`, `pack_taped`, Tela, 10 s dalla posa). Capi: `abito` 42 e 44 con forma 1 e agio 5; `gonna-ruota` e `abito` a 38 / 44 / 54; `corpetto-manica` 44; `gonna-piega` 44; `corpetto-piega` 54.
- **A1 Posa.** Zero coppie incrociate alla partenza sui cinque golden × tre taglie; scritta la distanza minima tra vertice e triangolo non esclusi. Se la posa incrocia: fermo, torna all'architetto (la premessa di AC-D2 cade; si corregge la posa, non il contatto).
- **A2 Incroci.** Zero coppie a riposo e a ogni campione di 0,25 s.
- **A3 Capo.** Criterio 2 della M4 e regole 5, 6, 7 passano alle soglie di oggi.
- **A4 Riposo.** `abito` 44 fermo (D81) entro 520 passi; nessun capo oltre il suo tempo di oggi + 20%; dopo il riposo nessun frame sopra 10 mm/s fino a 10 s, salvo dove succede già oggi (ruota 38).
- **A5 Scritti, senza soglia:** spostamento massimo di un vertice in un passo; candidati per vertice (massimo, 99°); coppie entrate in lista già sotto metà spessore; distanza minima tra strati a riposo.
- **Varianti, in ordine, entra la prima che passa:** V1 (AC-D1); V2 reazione sul triangolo; V3 spigolo–spigolo. **Leve, una alla volta:** `SKIP_RINGS` 2; spessore × `growth` durante la crescita; `TOUCH_REFRESH` 10. Se A5 dà oltre 16 candidati: `TOUCH_SLOTS` 24. Se lo spostamento a passo supera il margine: `TOUCH_REFRESH` 10. Se nessuna variante passa: all'utente.

**Regola d'arresto di T08** (abito 44 che cade, velocità del prodotto). Resta acceso se: `gpu/sim_abito_fall` al 95° ≤ 8 ms nativo; in Chrome il 95% dei frame ≤ 17,5 ms e `gpu/frame` ≤ 14 ms; `real/drape_rest_abito_44` ≤ 5 s; `gpu/sim` (50 mila × 15) ≤ 8 ms. Altrimenti, con un benchmark per ciascuna: (1) `apply` del contatto fuso nella prima passata della pelle (−30 dispatch a passo); (2) `ROUNDS_COMPACT` (−30; regole 5–7 da rimisurare, D87); (3) all'utente.

**Regole d'arresto di T12** (un tentativo, due varianti al più, soglie ferme). B1: nove taglie del corpetto ad agio 0 ferme entro 300 passi, CPU. B2: regole 5–7 e le righe del prodotto di `rest_on_the_distance_field` non peggiorano; le ruote dopo il riposo non vanno più veloci che senza; righe `Bvh` solo scritte. B3: proptest di `cpu_crease.rs` da 20° a 170° a riposo in 2 s. B4: nessun dispatch in più. Se fallisce: ramo non unito, il limite resta dichiarato.

## 7. Budget (id in `benches/budgets.json`)

| Id | Cosa misura | Oggi | Stima con il contatto | Budget |
| --- | --- | --- | --- | --- |
| `gpu/sim` | 50 mila vertici, 15 sotto-passi, telo steso | 3,25 ms | 4–4,5 | 8 ms (PLAN) |
| `gpu/sim_touch_50k` (nuovo) | lo stesso piegato in due strati a contatto | — | 5–6 | 8 ms |
| `gpu/sim_near_50k` (nuovo) | un rinnovo dei candidati | — | 0,8 | 1 ms |
| `gpu/sim_abito_fall` | abito 44, due passi a frame, 95° | 3,12 ms | 3,6–3,9 | 8 ms |
| `gpu/frame` | caduta in Chrome, 95° | 8,1–10,4 ms | 9,5–11,8 | 14 ms |
| `real/drape_rest_abito_44` | da "Addosso" a fermo | 3,80–3,83 s | da misurare | 5 s (PLAN) |
| `sim/pack_25k`, `scene/drape_build_abito` | con le liste di esclusione | — | +10% | 20 ms / 150 ms, 6 ms a fetta |
| `scene/drape_idle` | capo fermo | — | invariato | 0,05 ms |

Dispatch a passo: 30 × 17 = 510 oggi; 30 × 19 + 7 = 577 (+13%). Solo scritto: 50 mila × 30 passa da 6,48 a 8–9 ms (stima), oltre 8. Memoria: abito 0,8 MB (`near` 346 KB), 50 mila vertici 7 MB.

## 8. WebGPU e WASM

- Al più 8 buffer di storage per passata: `near` ne lega 7 (`pos`, `indices`, `cells`, `cell_items`, `skip_offsets`, `skip_entries`, `near`), `touch` 5, `cells.fill` 4. Due uniformi (`Uniforms`, `Touch`), nessuna dinamica nuova.
- Atomiche: `array<atomic<u32>>` in lettura e scrittura è WGSL di base; nessuna feature. Non misurato fuori da Metal e da Tint su Metal.
- Un dispatch non ha parametri: conteggi e maschera stanno nel blocco `Touch`.
- Somma prefissa in tre dispatch (somme di blocchi da 256, scansione dei blocchi in un'invocazione, offset per cella): nessun ciclo lungo in un solo filo.
- Dalla GPU tornano sempre e solo i 16 byte di D70: un trabocco dei candidati si vede nei test, non nel prodotto.
- In Chrome il costo è per dispatch (circa 10 µs, T28): contano i 67 dispatch in più, non i vertici.

## 9. Rischi e ripieghi

| Rischio | Ripiego |
| --- | --- |
| R1 La posa incrocia, o la carta schiacciata sta sotto lo spessore | A1; leva dello spessore × `growth`; correzione della posa come task a sé |
| R2 Due spigoli si passano senza che un vertice tocchi | Spessore 2 mm; V3 |
| R3 I contatti tengono sveglio il capo: "cade" più a lungo, 5 s a rischio | A4; attrito statico; se non basta: all'utente |
| R4 Cuciture arricciate (colmo, fondo manica) non chiudono più entro 1 mm | A3 su `corpetto-manica`; `SKIP_RINGS` 2 |
| R5 Troppi dispatch in Chrome; soglie di D101 superate | Leve di T08; D101 riscritta con i numeri nuovi |
| R6 Atomiche diverse tra backend, o ordine che entra nei risultati | AC-D7; primo commit di T05; test dei 10 giri |
| R7 Un incrocio sfuggito resta per sempre | Dichiarato; "Rimetti addosso"; il golden lo conta. Sgrovigliamento globale: task a sé, non pianificato |
| R8 Più di 16 candidati nelle arricciature fitte | Restano i più vicini; A5; 24 slot |
| R9 Un vertice fa più strada del margine in un passo | A5; `TOUCH_REFRESH` 10 |
| R10 Tutte le cadute cambiano forma | Golden per invarianti (D73); schermate e riferimenti rifatti in T10; PDF intatti |
| R11 La cura dell'ascella risveglia le gonne, come D96 | B2; ramo non unito |
| R12 Misurato solo su Apple | Dichiarato, come R7 e R10 della M4 |

## 10. Ondate (due autori mai sullo stesso file)

| Ondata | In parallelo |
| --- | --- |
| A1 | T01 (geometra), T02 (secondo geometra) |
| A2 | T03 |
| B1 | T04; poi T05 (geometra) e T06 (secondo geometra) |
| B2 | T07, poi T08 (core) |
| C | T09, poi T10 e T11; revisione mirata |
| D | T12; T13 solo se passa |

## 11. Decisioni

**Dell'utente (nessuna blocca; nessuna tocca file, licenze o dipendenze):**
1. **Budget dei capi grandi:** a 30 sotto-passi un capo da 50 mila vertici supera 8 ms con il contatto (stima). La domanda aperta dal 2026-11-26 su quale dei due numeri valga ora pesa.
2. **Niente collisione continua e niente sgrovigliamento:** scostamento dal PLAN; un incrocio sfuggito si cura solo con "Rimetti addosso".
3. **Spessore tra strati 2 mm:** è lo spazio che avranno fodere e strati; cambiarlo dopo rifà le tarature.
4. **Ascella:** la tappa D è l'opzione "task high" della decisione aperta del 2026-12-03; se l'utente preferisce il limite dichiarato, la tappa si toglie.

**Dell'architetto, da annotare:** AC-D1–AC-D11; soglie di D101 da riscrivere dopo T08; passate a sotto-passo da 17 a 19.

## 12. Revisione mirata (`docs/reviews/autocollisione-1.md`)

1. Il conto degli incroci è esatto, e cosa esclude?
2. Spento, il solver è quello di oggi al bit?
3. Due esecuzioni danno gli stessi byte nonostante le atomiche?
4. Una posizione passa dalla CPU? Cosa torna oltre i 16 byte?
5. C'è un buffer o un bind group creato nel frame a regime?
6. Quali capi fuori dai golden incrociano ancora, e la guida lo dice?
7. Quali regole d'arresto e quali leve sono scattate?


## 13. Addendum del 2026-12-10 — dopo le due sonde di T03

Fonti: `autocollisione-note.md` ("Da AC-T02", "Da AC-T03", "Da AC-T03 (seconda sonda)"), `mou-sim/src/touch.rs`, `mou-sim/src/place.rs` (`write`), `M4-note.md` ("Corpetto 54", "Da T20a"). Scritto leggendo, senza eseguire: ipotesi e stime sono segnate.

**Dove siamo.** La regola "se nessuna variante passa: all'utente" è scattata due volte. V2 + V3 a rinnovo 10 passa A2 e A3 su dieci capi; cade A4 (quattro capi sul tempo, due sui passi sopra soglia) e A1 su una posa. Questo addendum apre **un terzo e ultimo tentativo** (CLAUDE.md: tre tentativi diversi), a soglie ferme. Se cade, U1 va all'utente. U1 e U2 gli vanno dette subito, senza fermare il lavoro.

### 13.1 Decisioni (AC-D12–AC-D17; i numeri D li dà il coordinamento)

- **AC-D12 Variante e parametri (cambia AC-D1, AC-D5).** V2 + V3: vertice–triangolo con reazione sul triangolo, più spigolo–spigolo. È l'unica combinazione con A2 e A3 su dieci capi. V1 è ritirata (non si ferma su sette capi). `TOUCH_REFRESH` 10, 16 posti (24 dà gli stessi numeri), spessore 2,0 mm fisso, raggio 12 mm. Entrano nel prodotto solo se T03c passa.
- **AC-D13 Esclusioni (cambia AC-D4).** Vertice–triangolo: un anello, invariato (due anelli peggiorano). Spigolo–spigolo: esclusi solo gli spigoli che condividono un vertice del capo cucito (`EDGE_RINGS` 0); lo scostamento è confermato, perché è la sola lettura con zero incroci. Scartate, con il dato:
  - *vicinanza nella posa*: la posa è schiacciata (ruota × 0,05) e all'ascella è vicina per geometria; accecherebbe proprio le coppie che poi si incrociano;
  - *contatto solo tra pezzi diversi, o solo nello stesso pezzo*: gli incroci di V2 sono dei due tipi (ruota 38 e 54 dentro una metà del dietro; ruota 44 e manica 44 tra pezzi);
  - *distanza a riposo in mm lungo il capo cucito al posto degli anelli*: a 15 mm di passo e 2 mm di spessore la scala del difetto è la maglia, e gli anelli sul capo cucito sono già quella distanza contata in maglie; costerebbe coordinate di carta per vertice e geodetiche attraverso le cuciture. Resta una leva se cambia il passo della mesh.
  
  Dell'idea resta la gradazione, leva L1 di T03c.
- **AC-D14 Un lato preso sotto lo spessore non vale (completa AC-D2).** Una coppia di spigoli che entra in lista già di traverso e sotto lo spessore è "in prova" (bit 30 della voce): non spinge finché una passata la trova non di traverso o a spessore pieno; da lì è una coppia normale. Vertice–triangolo non cambia (misurato: con V1 e V2 la posa incrociata si scioglie al primo passo). A rinnovo 10 nessuna coppia entra così dopo la posa (misurato), quindi la regola agisce solo alla partenza. Serve anche ai capi dell'utente, la cui posa nessun golden garantisce. Da provare (C4).
- **AC-D15 La posa non incrocia: si corregge in `place.rs` (A1 resta).** Causa indicata, da confermare: `write` mette il vertice 2 mm fuori dalla superficie di lavoro e, se è a meno di 0,5 mm dalla pelle, lo sposta lungo la pendenza del campo. All'ascella della 54 la forma è sotto la pelle e il vuoto tra torso e braccio è 5,5 mm: la pendenza indica la parete più vicina, non quella del pezzo. Un vertice della manica può uscire dalla parte del torso, uno del corpetto dalla parte del braccio. Indizi: vertici spostati 0 / 2 (0,09 mm) / 11 (2,06 mm) a 38 / 44 / 54; distanza minima nella posa 8,39 / 4,52 / 1,81 mm; incroci solo alla 54, sette per lato sul giro manica. Seconda causa possibile: due pareti affacciate a meno di 4 mm, ogni telo 2 mm fuori dalla sua.
- **AC-D16 Dati e costo sulla GPU (cambia AC-D6, AC-D8). Stime.**
  - *Lista propria degli spigoli*: il lato ricordato vuole un posto per coppia; dalle righe dei vertici non si ricava, perché l'anello escluso copre proprio le coppie che servono.
  - *Buffer nuovi*: `edge_ends` (2 `u32` per spigolo, statico); `edge_near` (16 `u32` per spigolo: bit 31 lato, bit 30 in prova, bit 29 livello se entra L1); `push` (accumulatore atomico per vertice, 4 `i32`: xyz in virgola fissa a 1/65.536 mm e il conto; solo `atomicAdd`, quindi stessi byte a ogni giro).
  - *Tabella*: una sola con due sezioni (triangoli, spigoli), cioè gli stessi 5 dispatch.
  - *Dispatch*: a rinnovo 8 (`near_edges` in più); a sotto-passo 20 (`touch`, `touch_edges`, `apply_touch`; 21 se azzerare `push` ne vuole uno). A passo 30 × 20 + 3 × 8 = 624, +22% su oggi (AC-D8 ammetteva 577). In Chrome circa +1,1 ms a passo, +2,3 ms a frame a due passi: `gpu/frame` stimato 10,4–12,7 ms su 14.
  - *Memoria*: abito 44 circa 15,4 mila spigoli, `edge_near` 1,0 MB, contatto in tutto circa 2,2 MB (era 0,8); 50 mila vertici circa 20 MB (era 7).
  - *Capo da 50 mila*: `gpu/sim_near_50k` con gli spigoli è stimato a 2–2,5 ms; il budget di 1 ms era dei soli vertici e si riscrive dopo la misura di T05. Vincola `gpu/sim` ≤ 8 ms del PLAN, stimato a 7,5–8,5 ms già a 15 sotto-passi: a rischio (U2).
  - *Parità*: l'oracolo somma in virgola fissa come lo shader (T02b).
- **AC-D17 A4 non si rilegge senza l'utente.** D81, "+20%", "520 passi" e "nessun passo sopra 10 mm/s dopo il riposo" restano come scritti. T03c scrive anche i numeri che servirebbero a una lettura diversa (C5).

### 13.2 AC-T03c — terza sonda: perché non si ferma, e tre leve

Geometra: causa ignota del mancato riposo, ma metodo e caso minimo sono pronti e il solver è delicato. File: `mou-sim/src/touch.rs` (opzioni di `TouchTuning`, spente = byte di oggi), `mou-sim/tests/cpu_touch.rs`, `mou-core/tests/touch_probe.rs`, nota "Da AC-T03c". Resoconto di 25 righe al più; le tabelle vanno in nota.

**Che cosa si sa.** In tutte le corse che non si fermano i vertici svegli sono vertici cuciti: abito 44 con V2 sulla cucitura del fianco; abito 38 e ruota 38 con V3 sul centro dietro, con tutte e tre le letture degli anelli. Il contatto tratta una classe saldata come un punto per le esclusioni, ma spinge i suoi vertici uno per uno, dopo `links`. Ipotesi, non provata: è questo.

**Leve, scritte prima di misurare.**
- **L3 Classe saldata come un punto.** Le correzioni del contatto (proprie, reazioni, spigoli) dei vertici di una classe si raccolgono sulla classe e ogni vertice riceve la media. Sulla GPU `push` è indicizzato dal rappresentante della classe, uno `u32` statico in `RestVertex.pad`.
- **L1 Spessore graduato per vicinanza a riposo.** Le coppie di spigoli di livello 1 (un estremo dell'uno entro un anello di un estremo dell'altro, sul capo cucito: quelle che la prima lettura escludeva) hanno spessore 0 o 0,5 mm invece di 2,0: non si passano, possono toccarsi. Motivo: escluse del tutto, la ruota 38 incrocia; a spessore pieno, non si ferma.
- **L2 Sfumatura.** La spinta di una coppia di spigoli sale da 0 a 1 nei primi 0,15 di `s` e `t` dai due estremi, e nel seno tra `EDGE_ACROSS` e il doppio: il contatto non si accende di colpo.

**Regole d'arresto.**
- **C0 Diagnosi prima delle leve.** Sul libro (V3, 0 anelli, senza attrito statico: non si ferma) e sull'abito 38 (V3), per i vertici svegli e i loro gemelli cuciti, negli ultimi 8 sotto-passi:
  - correzione di ogni passata (`links`, contatto proprio, reazioni, spigoli, pelle);
  - apertura della coppia cucita;
  - per ogni coppia di spigoli: di traverso sì o no, `s`, `t`, seno, altezza, lato;
  - angolo della piega sulla cucitura, misurato.
  
  Verdetto scritto: classe divisa, coppie che si accendono e spengono, coppie premute nella piega, altro. L'ordine delle leve è L3, L1, L2; la diagnosi può cambiarlo, ma l'ordine si scrive prima di misurare.
- **C1 Caso minimo prima dei capi.** Una leva va sui capi solo se il libro con V3 si ferma al criterio di `with_the_reaction_the_book_comes_to_rest`.
- **C2 Capi.** Prima i sei che cadono (abito 42, 38, 44; ruota 38, 44, 54), poi tutti e dieci per la prima leva che passa sui sei: A2, A3, A4 come scritte. Due corse con gli stessi byte su abito 44 e ruota 44.
- **C3 Tetto.** Tre leve da sole, due valori al più ciascuna, più una combinazione delle due migliori. Poi basta.
- **C4 Posa incrociata.** `corpetto-manica` 54 con AC-D14, sulla posa di oggi (prima di T14): zero coppie dal primo passo (`TOUCH_EARLY`) e a ogni campione; A3; riposo entro oggi + 20%. Se cade: AC-D14 ritirata, e T14 blocca la tappa B.
- **C5 Scritti, senza soglia** (servono a U1): per capo, spostamento massimo e al 99° tra lo stato a riposo e 10 s; velocità massima nei passi sopra soglia; vertici svegli; abito 38 a 20 s.
- **C6 Esito.** Passa: la tappa B riparte con AC-D12–AC-D16 e le leve entrate. Non passa: U1 all'utente con la tabella; nessuna soglia toccata.

### 13.3 Task nuovi e cambiati

| Task | File | Fatto quando | Dipende da |
| --- | --- | --- | --- |
| **T03c** Terza sonda | §13.2 | C0–C6 | — |
| **T14** Posa del giro manica | `mou-sim/src/place.rs`, `mou-core/tests/sim_place_golden.rs` | Vedi sotto la tabella | T03c (C4 vuole la posa di oggi) |
| **T02b** Oracolo in virgola fissa | `mou-sim/src/touch.rs`, `tests/cpu_touch.rs` | V2 + V3 e le leve entrate diventano il contatto specificato; somme in 1/65.536 mm; i 37 test passano; spento = byte di oggi | T03c |
| **T04** (cambia) | come prima | in più: `edge_ends`, rappresentante di classe in `RestVertex.pad`, livelli se entra L1; proptest su simmetria e ordine | T02b |
| **T05** (cambia) | come prima, più `near_edges.wgsl` | in più: righe degli spigoli uguali alla CPU al bit; `gpu/sim_near_50k` con gli spigoli misurato per primo | T04 |
| **T06** (cambia) | `touch.wgsl`, `touch_edges.wgsl`, `apply_touch.wgsl`, `solver.rs` | GPU = CPU entro 0,001 mm sui casi di T02 e sui due colmi incrociati; stessi byte in 10 giri | T04 |
| **T08** (cambia) | come prima | leve nell'ordine: `apply_touch` fuso nella prima passata della pelle; raggio degli spigoli 8 mm (righe piene: il più vicino lasciato fuori è a 3,8 mm); `ROUNDS_COMPACT`; utente | T07 |
| **T09** (cambia) | come prima | in più: zero incroci nella posa per ogni caso (A1 nei golden) | T07, T14 |

**T14, fatto quando:**
1. Primo commit, la misura: dei vertici delle 14 coppie, quanti sono stati spostati da `write`; la posa senza quella spinta incrocia? Se la causa è un'altra: nota, e torna all'architetto.
2. Rimedio, due forme al più: (a) la spinta va lungo la normale del vertice e si ferma al colmo del campo; (b) dove un'altra parete è più vicina dell'offset, l'offset scende a metà del vuoto.
3. Zero coppie incrociate nella posa (`cross::crossings`) sui cinque golden × 38 / 44 / 54, su abito 42 e sulle nove taglie di `corpetto-manica` e `abito`.
4. Nessun vertice sotto la pelle vera.
5. Le pose senza vertici spostati restano agli stessi byte.
6. `drape_golden` alle soglie di oggi; `sim/place_abito` ≤ 20 ms.

Se le due forme cadono, la posa resta, AC-D14 la regge, e rileggere A1 diventa una domanda per l'utente.

**Ondate.** T03c da solo. Poi in parallelo T14 (`place.rs`), T02b (`touch.rs`) e, dopo T02b, T04 (`pack.rs`). T05 e T06 come in §10, due Fable al più.

### 13.4 Rischi in più

| Rischio | Ripiego |
| --- | --- |
| R13 V3 porta il capo da 50 mila oltre gli 8 ms | misura al primo commit di T05; leve di T08; U2 |
| R14 Righe degli spigoli piene (fino a 844, il più vicino lasciato fuori a 3,8 mm) | raggio degli spigoli 8 mm, misurato in T08 |
| R15 Una coppia "in prova" lascia passare un incrocio vero | C4; a rinnovo 10 nessuna entra così dopo la posa; il golden conta |
| R16 Il rimedio della posa cambia le cadute di sei pose (quelle con vertici spostati) | golden per invarianti (D73); soglie ferme; i PDF non c'entrano |
| R17 L3 apre le cuciture o cambia la caduta | A3 in C2 |
| R18 Terzo tentativo fallito | U1 |

### 13.5 Decisioni dell'utente

1. **U1 — solo se T03c non passa A4 com'è scritta.** Come si legge il riposo con il contatto:
   - (a) A4 resta e il contatto non entra nel prodotto;
   - (b) lettura sul prodotto: abito 44 entro 520 passi (invariato); ogni capo fermo secondo D81 entro 600 passi; dopo il riposo conta lo spostamento (al più 1 mm fino a 10 s) e non la velocità, perché a riposo il solver dorme.
   
   Con V3 com'è oggi (b) passerebbe sul tempo per tutti tranne l'abito 38, che non si ferma e va curato in ogni caso. Lo spostamento non è ancora misurato (C5).
2. **U2 — costo di V3.** Dispatch a passo +22% invece di +13%; il capo da 50 mila vertici è stimato al limite degli 8 ms già a 15 sotto-passi. La domanda aperta dal 2026-11-26 su quale numero valga pesa di più. Non blocca: lo misurano T05 e T08.
3. Restano le quattro di §11.

**Dell'architetto, da annotare:** AC-D12–AC-D17; "spigolo–spigolo" esce dall'elenco "Fuori, dichiarato" di §1; AC-D8 riscritta dopo T08.


### 13.6 Addendum del 2026-12-10 (secondo) — la posa del giro manica dopo la misura di T14

Fonti: `autocollisione-note.md` ("Da AC-T14", "Da AC-T03c"), `mou-sim/src/place.rs` (`write`, `place_piece_on`), `mou-sim/src/cross.rs`, `mou-core/src/scene/drape.rs` (`place`, `pack`), `mou-core/tests/sim_place_golden.rs`, `M4-note.md` ("Corpetto 54"). Scritto leggendo, senza eseguire: i costi e l'esito sulla pelle sono stime.

**Dove siamo.** La causa indicata in AC-D15 non è quella: senza la spinta di `write` le coppie sono le stesse 14. È la "seconda causa": al fondo del giro manica la forma chiude l'ascella e i triangoli di corpetto e manica, a offset 0, distano meno di 1 mm; ogni telo esce di 2 mm verso l'altro e lo attraversa già a 0,5 mm (0 / 6 / 12 / 14 / 14 coppie). Succede a 48, 50, 52, 54 di `corpetto-manica` (16 / 20 / 14 / 14); 38–46 e `abito` sono puliti. AC-D14 è ritirata e il contatto non entra nel prodotto finché l'utente non decide U1: la posa deve essere pulita da sola. Le forme (a) e (b) di §13.3 cadono: (a) non può bastare, (b) guardava la pelle e non l'altro pezzo.

**AC-D18 Nel vuoto stretto fra due pezzi l'offset scende a 0,4 del vuoto (sostituisce la causa di AC-D15 e le due forme di T14).**
- *Principio.* Se ogni vertice di un triangolo si sposta di al più `0,4 · g`, con `g` la distanza del triangolo dai triangoli dell'altro pezzo a offset 0, allora per ogni coppia di punti dei due teli `|u(p) − u(q)| ≤ 0,8 · |p − q|`: i triangoli spostati non hanno punti in comune. Vale per qualunque direzione dello spostamento, quindi non serve sapere come sono girate le normali (misurato: non sono opposte, ogni telo esce di lato). Il margine che resta, `0,2 · g`, copre l'arrotondamento a `f32`.
- *Regola.* Offset del vertice = `min(OFFSET_MM, GAP_SHARE · g_v)`, `GAP_SHARE` = 0,4. `g_v` è il minimo, sui triangoli attorno al vertice, della distanza (fra triangoli, non fra vertici: i vertici distano 4,7 mm e i triangoli si sfiorano) dai triangoli dell'altra maglia che non hanno un vertice nella stessa classe saldata. Oltre 5 mm la regola non agisce.
- *Cuciture, specchi, metrica.* Per classe saldata vale il minimo: la cucitura parte chiusa. Si calcola sui vertici tracciati; metà specchiate e copie ereditano, quindi lo specchio resta al bit. `metric0` non cambia: si prende a offset 0.
- *La pelle ha l'ultima parola.* Dopo l'offset ridotto, la spinta di `write` resta com'è, con `HANG_CLEAR_MM` pieno: nessun vertice parte sotto la pelle. È il punto debole: la prova copre l'offset, non la spinta (R19).
- *Quando scatta.* Solo se il conto esatto (`cross.rs`) trova incroci fra due maglie diverse nella posa di oggi, e solo fra quelle due maglie. Una posa pulita non viene toccata: stessi byte per costruzione, non per soglia. Scartata la regola sempre accesa: lungo una cucitura piana con passi corti (colmo arricciato, tratti brevi) triangoli non saldati di due pezzi stanno entro 5 mm e la regola cambierebbe pose pulite senza motivo.
- *Un giro solo.* Dopo la correzione il conto si rifà. Se restano coppie resta la posa che ne ha meno; il numero va in `GapStats` e nel log; il golden lo conta.
- *Dove.* È una passata sul capo intero, non del pezzo: dopo l'ultimo `place`, prima di `Sewing::set_start`, dentro `pack` di `drape.rs`. `place_piece` e `place_piece_on` danno i byte di oggi.
- *Determinismo.* `f64`, ordine fisso (maglie nell'ordine della tabella, triangoli crescenti), minimi, nessuna trigonometria: stessi byte a ogni esecuzione e su ogni target.
- *Scartate.*
  - *Strati ordinati (manica fuori dal corpetto):* in una piega i due teli escono l'uno verso l'altro; un offset in più li avvicina.
  - *Direzione mescolata verso la normale media:* con normali opposte è questa stessa regola; negli altri casi tiene la parte comune dello spostamento, ma vuole la normale dell'altro pezzo nel punto affacciato e perde la prova.
  - *Rilassamento della posa con il contatto V2:* porta nel prodotto il contatto che non ci entra; e "si scioglie al primo passo" vale anche senza contatto (C4, riga "Oggi"), quindi non dice nulla di V2.
  - *Vuoto misurato contro la superficie di lavoro del corpo:* ogni vertice vedrebbe la parete di fronte anche dove nessun pezzo la copre (`corpetto-piega` senza manica cambierebbe byte).

**Tipi e firme.**
- `mou-sim/src/place.rs`: `Placed` guadagna `surface: Vec<[f32; 3]>` (il punto a offset 0) e `normal: Vec<[f32; 3]>` (unitaria), specchiati da `write_mirrored`. Il corpo del ciclo di `write` diventa `pub(crate) fn set_off(point, unit, offset_mm, clear_mm, skin) -> DVec3`, usato anche dalla passata.
- `mou-sim/src/cross.rs`: `crossings_between(positions, indices, weld, mesh_of: &[u32], work, each)`: solo coppie di maglie diverse, filtro prima dei predicati.
- `mou-sim/src/gap.rs` (nuovo):
  - `pub const GAP_SHARE: f64 = 0.4`; `pub struct GapWork` (buffer riusati).
  - `pub struct GapInput<'a> { positions: &'a mut [[f32; 3]], surface, normal: &'a [[f32; 3]], indices: &'a [u32], mesh_of: &'a [u32], twin: &'a [u32], links: &'a [Link], skin: Option<&'a dyn Collider>, offset_mm: f64 }`, con gli array nella numerazione del capo e `twin` = il vertice di cui uno è lo specchio.
  - `pub struct GapStats { crossed_before, narrowed, crossed: u32, least_mm: f32 }`.
  - `pub fn narrow(input: &mut GapInput<'_>, work: &mut GapWork) -> GapStats`.

**Task.**

| Task | File | Fatto quando | Dipende da |
| --- | --- | --- | --- |
| **T14** (riscritto) Posa pulita fra due pezzi | `mou-sim/src/gap.rs` (nuovo), `place.rs`, `cross.rs`, `mou-sim/tests/gap.rs`, `gap_no_alloc.rs`, `mou-core/tests/sim_place_golden.rs`, `benches/benches/sim_place.rs`, `benches/budgets.json` | Vedi sotto | — (C4 è chiuso) |
| **T14b** La passata nel prodotto | `mou-core/src/scene/drape.rs`, un test in `mou-core/tests/` | `narrow` in `pack` prima di `set_start`, con il campo del prodotto; span `tracing` `drape.pose_gap`; nessuna allocazione a regime; `corpetto-manica` 54 dalla scena: zero coppie; abito 44: `Garment` agli stessi byte di oggi; `scene/drape_build_abito` ≤ 150 ms e ≤ 6 ms a fetta | T14 |

T09 resta com'è (dipende da T14b). Ondate: T14 da solo, poi T14b.

**T14, fatto quando:**
1. **Primo commit, la misura** (sonda `--ignored` in `sim_place_golden`, nessun byte di posa cambia; tabella in nota "Da AC-T14"). Per `corpetto-manica` alle nove taglie:
   - vuoto minimo fra triangoli a offset 0;
   - vertici che la regola restringe, quanti fuori dal fondo del giro (lungo il resto della cucitura) e di quanto;
   - dei vertici ristretti, quanti finiscono sotto `HANG_CLEAR_MM` del campo (li sposterebbe la spinta) e quanti a offset 0 sono sotto la pelle vera;
   - costo del conto fra maglie diverse su abito 44.

   Arresto: se a offset 0 una taglia incrocia o il vuoto è sotto 0,01 mm, la prova non ha margine: nota, e torna all'architetto.
2. **Forme, due al più, nell'ordine.**
   - (a) La regola di AC-D18, con la spinta di `write` dopo.
   - (b) Solo se (a) lascia coppie su un caso del punto 3: *spinta condivisa*. Per un vertice ristretto la pelle si legge nel punto di mezzo fra la sua posizione e il punto affacciato dell'altro pezzo, alla quota `HANG_CLEAR_MM` + metà del vuoto + il suo offset; lo spostamento che ne esce vale per il vertice. I due teli si muovono come la superficie di mezzo, invece di essere proiettati sulla stessa quota del campo, che li metterebbe l'uno sull'altro.
3. Zero coppie incrociate nella posa (conto esatto, tutte le coppie), con la pelle e senza, su: i cinque golden × 38 / 44 / 54, abito 42 con forma 1 e agio 5, le nove taglie di `corpetto-manica` e di `abito`. La colonna "crossed" di `sim_place_golden` diventa un'asserzione.
4. Nessun vertice sotto la pelle vera (l'asserzione che c'è, estesa alle nove taglie di `corpetto-manica`).
5. Byte:
   - una posa con zero coppie prima della passata esce identica (asserito su ogni caso pulito);
   - nei capi corretti cambiano solo i vertici ristretti e i loro specchi;
   - `metric0` mai;
   - copie e metà specchiate al bit;
   - cuciture lungo linee comuni entro `SHARED_MM` / `HUNG_SHARED_MM`;
   - stessi byte due volte e da un `GapWork` usato;
   - zero allocazioni a regime.
6. Test di `gap.rs`.
   - Proptest: due teli affacciati con vuoto e normali a caso, puliti a offset 0; dopo `narrow` senza pelle zero coppie e `|u| ≤ 0,4 · g` su ogni vertice.
   - Casi a mano: cucitura piana fianco a fianco (intatta), piega con la linea saldata sul fondo, copia a specchio affacciata (due gambe), pezzi lontani (intatti), classe saldata con due vuoti diversi (il minimo).
7. `drape_golden` alle soglie di oggi.
8. Budget: `sim/place_abito` con la passata dentro ≤ 20 ms (oggi 3,79; stima +0,5–1,5). Id nuovo `sim/pose_gap_manica_54` (il ramo che corregge): stima 2–4 ms, budget 6 ms (una fetta).

Se cadono le due forme: `narrow` resta spento, la posa è quella di oggi, e A1 su `corpetto-manica` 48–54 diventa una domanda per l'utente (U3: limite dichiarato, o un task sulla forma all'ascella).

**Rischi in più.**

| Rischio | Ripiego |
| --- | --- |
| R19 I vertici ristretti restano a decimi di millimetro dalla superficie di lavoro, che all'ascella è sotto il campo: la spinta li proietta sulla stessa quota e li reincrocia | misura al primo commit; forma (b); conto rifatto dopo la correzione |
| R20 Sul corpo di un utente la superficie di lavoro si tocca già a offset 0 | la passata non può nulla: `GapStats::crossed`, log, posa con meno coppie |
| R21 Pieghe dentro lo stesso pezzo (manica a kimono) non sono coperte: la regola guarda maglie diverse | dichiarato; il conto dei golden le vede; task a sé con anelli esclusi |
| R22 Capo da 50 mila vertici: il conto è una sola unità di lavoro, stimato 5–15 ms, oltre la fetta di 6 ms | fuori dal frame (si costruisce a gesto finito); da spezzare per celle se la misura lo conferma |
| R23 La posa di `corpetto-manica` 48–54 cambia, e con lei la caduta | golden per invarianti (D73), soglie ferme; i PDF non c'entrano |
| R24 La causa a monte resta: la forma chiude l'ascella sotto 1 mm, ed è la superficie da cui si taglia | non qui: cambiarla cambia i cartamodelli e i PDF golden |

**Decisioni.**
- *Dell'utente, nessuna blocca.* U3 solo se cadono le due forme. Da dirgli insieme a U1: senza il contatto nel prodotto T14 non cambia ciò che si vede (oggi gli incroci della posa spariscono al primo passo, tornano in caduta e a riposo sono zero); dà l'invariante A1 nei golden ed è la condizione per qualunque contatto futuro. Se U1 chiude con (a), T14 si può rimandare.
- *Dell'architetto, da annotare.* AC-D18; AC-D15 corretta nella causa; T14 non dipende più da T03c; `Placed` con due campi in più; id di budget nuovo.

**Del coordinamento (2026-12-10).** T14 e T14b rimandati finché l'utente non decide U1: senza contatto nel prodotto non cambiano ciò che si vede, e cambierebbero la caduta di `corpetto-manica` 48–54.
