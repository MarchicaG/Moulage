# M4 — Note tra i task

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Note brevi che un task lascia ai successivi. Il piano è `docs/plans/M4.md`; le decisioni D60–D75 sono in `docs/DECISIONS.md`.

## Dalla M3 — cosa è fragile tra ciò che la M4 usa (revisione `docs/reviews/M3-1.md`, domanda 8)

- **Contorno dopo orlo e apertura** (`PatternScene::opened`): dopo la correzione m1 nessun segmento d'orlo sotto 0,05 mm sui capi veri; su orli fatti a mano molto ondulati non è garantito oltre 0,01 mm. T01 non deve presumere segmenti lunghi: ricampiona il bordo.
- **`SeamTable`, lati `twin`** (centro dietro cucito a specchio): sono lo stesso bordo due volte; nessun test li istanzia come due pezzi. T02 deve coprirli con un test proprio.
- **Pince a V:** sono cuciture solo se il cuneo è un pezzo; in `v_waist_bodice.json` i due lati differiscono di 5,5 mm (90,30 / 95,83). T02: decidere cosa fa la coppia quando i lati non sono uguali (pari frazione) e dirlo.
- **Corrispondenza pezzo–corpo:** `FlatPiece.uv` è l'appiattimento **prima** di orlo e apertura; nessun test lega un punto del contorno aperto a un punto della mesh. È il lavoro di T04 (mappa armonica dal pezzo finale al contorno base).
- **Pelle:** nel 2% dei corpi casuali la pelle si autointerseca al piano di simmetria (fino a 4 vertici, 4,3 mm); non verificato sui corpi che escono dal fit delle misure. T14 (SDF) deve verificarlo alle nove taglie e agli estremi dei cursori e scegliere un segno robusto.
- **Forma dentro la pelle all'ascella** con spalle strette su corpo grande (fino a 7 mm): la collisione va sempre sulla pelle (`BodyScene::skin_positions`), mai sulla forma né sull'agio (D67). T14 verifica quale superficie serve `BodyScene::bvh()`.
- **Mani davanti all'addome** (posa del corpo base, decisione dell'utente aperta): regola 3 della sonda T07 e ripiego R5.
- **`FlatPiece.darts`** è vuoto per le pince a V (solo labbri `RimKind::Dart`).
- **Proposta di pince spenta** (M3-T38): `mou_pattern::darts` non è collegato al prodotto; la M4 non lo usa.

## Da T08 — per T06, T09, T10, T13, T25 (2026-11-22; `89fc671`, `83085d0`, `b63e270`)

- **Renderer:** `Renderer::set_cloth(Option<ClothBuffers>)` e `set_cloth_style(ClothStyle)`; `set_position_source` e `position_source()` tolti. Il capo è disegnato nella passata `main`, dopo il corpo e prima dei pezzi. `app.rs` non è toccato: lo collega T09.
- **`ClothBuffers { positions, normals, rest, indices: wgpu::Buffer, index_count: u32 }`** (aiuti `ClothBuffers::create`, `upload`). Layout scritti in testa a `mou-render/src/cloth.rs`; tutti i vertex buffer hanno passo 16 byte:
  - `positions`: xyz + massa inversa (ignorata dal disegno), letto `Float32x3`; usi minimi VERTEX, STORAGE, COPY_DST; in WGSL `array<vec4<f32>>`.
  - `normals`: xyz + un float non usato, verso il dritto; stessi usi; `array<vec4<f32>>`.
  - `rest`: `ClothRest { uv: [f32; 2] in mm, piece: u32, pad: u32 }`; `Float32x2` a 0, `Uint32` a 8.
  - `indices`: u32, tre per triangolo (`index_count` multiplo di 3); usi INDEX, STORAGE, COPY_DST.
- **Verso:** triangoli antiorari visti dal dritto; dritto e rovescio si distinguono dal verso, non dalla normale. **Lo specchio del renderer non riflette il capo:** le copie in specchio sono vertici veri della simulazione (D62).
- **`ClothStyle { face, back: [f32; 4] lineari, sheen }`**: uniforme di 48 byte al gruppo 1; `sheen`, `rest.uv` e `piece` passano già ma lo shader non li legge (T25).
- **Numeri:** `gpu/main` 0,31 ms con 26.900 triangoli di corpo e 100.000 di tessuto a 1280×720 (budget 6); misura nuova `gpu/main+cloth100k` in `scripts/checks/bench.mjs` (esempio `mou-render/examples/main_cloth.rs`, corpo sintetico: quando T09 collega `app.rs`, `headless` misurerà il capo vero). A regime nulla è creato nel frame; `cloth_no_alloc.rs` misura 8 blocchi di wgpu per frame su Metal (interni a wgpu, uguali con 8 o 100.000 triangoli).

## Dal primo commit di T03 — protocollo di "Addosso" (2026-11-22; `95b4b51`)

- Comandi `Command::SetWorn { on }` e `Command::Redrape {}` (TypeScript `{type:'setWorn', on}`, `{type:'redrape'}`): non sono `Edit`, non entrano nella storia né nel file (test `drape_protocol.rs`).
- Vista: `UiUpdate.drape: DrapeView { state: DrapeState }`, mandata nel primo update; `DrapeState` = `off` | `unavailable { reason: DrapeUnavailable }` | `preparing` | `falling` | `still`; `DrapeUnavailable` = `notBuilt` | `deviceLimits` | `deviceLost`.
- **Oggi il motore vero risponde `unavailable / notBuilt`** a `setWorn on` (onesto finché T03 non costruisce il capo): T03 toglie `notBuilt` quando il nodo `scene/drape.rs` esiste.
- Client finto (`apps/web/src/core/fakeClient.ts`): `advanceDrape()`, `drapeTiming = { preparingMs, fallingMs }`, `wornUnavailable`, `loseDrape(motivo)`.
- `app_no_alloc` è caduto una volta su tre sotto il carico di compilazione di altri autori (35 blocchi su 600 frame): da ricontrollare a macchina scarica alla chiusura della tappa A.

## Da T11 — interruttore "Addosso" nel web (2026-11-22; `1dc8b50`)

- Scheda `.worn-card` in alto a destra nella vista 3D (Corpo, Pezzi, Cartamodello; nulla in Linee; sul telefono in Cartamodello solo nella scheda "Corpo"). Stato in parole, "Rimetti addosso" solo con il capo addosso. Chiave `localStorage` `moulage.worn`.
- **Per T03:** quando il motore costruisce il capo, in `apps/web/e2e/worn.spec.ts` la costante `WHAT_ON_DOES` passa da `'unavailable'` a `'worn'` (il ramo è scritto ma mai girato contro il motore vero). In Linee nascondere il capo è compito del motore: la UI nasconde solo la scheda.

## Da T05 — solver di riferimento su CPU (2026-11-22; `f9059b2`, `9a830ba`, `70ef210`, `c59c317`)

**Per T06, T07, T13 (formato).** `mou-sim/src/cpu.rs`: `step(&mut State, &Cloth, &Fabric, &Settings, &impl Collider)`, `substep(.., &Uniforms, StrainScheme, ..)`, `trait Collider { fn sample(&self, p) -> (distanza con segno, gradiente unitario) }`, `Cloth::check`.
- Stato, 16 byte per vertice: `pos` (xyz, w), `vel`, `disp` (spostamento del sotto-passo: è il `prev` di D66), `delta` (appoggio dei Jacobi). **`pos.w` è 1/area nodale, non 1/massa** (scostamento dalla lettera di D65, accettato): la densità sta nelle uniformi, così cambiare tessuto tocca solo uniformi (D69).
- Topologia (`Cloth<'a>`): `tris` + `tri_order` + `tri_colors`; `tri_rest` (32 B: `inv[4]` della matrice degli spigoli in uv, `metric0[3]`, `inv_area`); `hinges` (32 B: `v[4]`, `k[4]`); `links` (16 B: `a, b, rest0, rest1`, ordinati per colore, con `link_colors`; cucitura `rest1 = 0`, cordone `rest1 = lunghezza / rapporto`); CSR `vert_tris`, `vert_hinges`; `Uniforms` 64 B. Al più 6 buffer per passata.
- Convenzioni: u = trama, v = ordito; metrica al tempo s = `metric0 + s·(I − metric0)` (non `mix()`: con (1,0,1) è identica al bit). Passate in ordine: `predict` → `strain_colored` (una per colore) o `strain_jacobi` → `bend` (cerniere quadratiche di Bergou) → `links` → `collide` → `velocity`; dentro il triangolo: sbieco, trama, ordito.
- `Fabric::TELA` (150 g/m², ordito 1,2e6, trama 1e6, sbieco 1e5 g/s², piega 8e3 g·mm²/s², attrito 0,4), non misurato, sta in `cpu.rs`: T21 lo sposta in `fabric.rs`. Appoggi che T06 sostituisce: `ClothBuffers::build`, `tri_rest_from_uv`, `hinges_from_uv`, `vertex_rows`, `greedy_colors`, `inverse_nodal_areas`.

**Prove passate.** Striscia appesa contro ρ·g·L²/(2k): +0,11% a colori, +0,9% Jacobi (l'eccesso scala come dt²); toppa: interni fermi entro 0,0004 mm; sbieco nel regime molle 2,89 contro 3 teorico; 10.000 passi senza NaN, stessi byte, zero allocazioni; sfera mai sotto 2,0000 mm; piano inclinato entro lo 0,3% dall'angolo d'attrito. Costo: 12.100 vertici, 15 sotto-passi, 12,9 ms a colori (8 colori), 25,6 Jacobi (test ignorato, non criterion).

**R1 confermato — striscia di 550 mm, passo 10 mm, Tela** (vero: 0,19 mm):

| Schema, taglio dei quadrati | 15 sotto-passi | 20 | 30 |
| --- | --- | --- | --- |
| Colori, diagonali uguali | 13,6 mm, 2,5% (triangolo peggiore 9,5%) | 7,7 mm, 1,4% | 3,5 mm, 0,64% |
| Colori, a scacchiera | 22,1 mm, 4,0% (15%) | 12,4 mm, 2,25% | 5,5 mm, 1,0% |
| Jacobi | 108 mm, 19,6% | 60,9 mm, 11% | 27,2 mm, 4,9% |

Jacobi è fuori (47 sotto-passi per il 2%). A colori il risultato dipende dal taglio dei quadrati e dall'ordine dei colori: dato per T01 (diagonali uguali) e T06.

**Tre cose che non reggono con Tela a 15–30 sotto-passi (schema non cambiato; le decide T07 con l'architetto):**
1. **Sbieco:** a 15 e 30 sotto-passi lo sbieco cede meno dell'ordito (rapporto 0,84–0,90; 1,12 solo a 60): la cedevolezza del solver copre quella del tessuto.
2. **Cordone e cuciture arricciate:** uno spigolo di bordo a riposo dimezzato arriva al 75% (non al 50%), perché la tela resiste alla compressione quanto alla trazione. Proposta: cedevolezza in compressione.
3. **Piega:** rigidezza efficace limitata (sbalzo di 100 mm, piega 8e5, 15 sotto-passi: 91 mm contro 23 della trave); fattore 1/(A0+A1), un terzo di Bergou; lungo le diagonali fino a 3 volte più rigida.

**Per T17, T26:** rumore di velocità a riposo in f32 0,03–0,22 mm/s a 15–30 sotto-passi: la soglia del sonno sta sopra, e una soglia di sola velocità ferma troppo presto (l'ultimo decimo di mm è lento). Nel regime rigido a colori l'ultimo colore è quasi scarico: rumore per colore nel "dove tira".

## Da T01 — mesh di simulazione di un pezzo (2026-11-22; `7876c89`…`5346402`)

**Per T02, T04, T06, T03.** `mou-sim/src/mesh.rs`: `mesh_piece(&MeshInput, &mut MeshWorkspace, &mut SimMesh) -> Result<(), MeshError>`.
- `MeshInput { piece: &PatternPiece, counts: &[u32], centre: &[Option<CentreKind>], grain: DVec2, step_mm: f64, diagonals: Diagonals }`; costanti `GRAIN_UP`, `STEP_MM`; `segments(len_mm, step_mm)` dà il conteggio di un tratto da solo.
- `SimMesh` (SoA, u32, tutto f64: l'arrotondamento a f32 spetta a T06): `rest` (tavolo, y in giù), `fabric` (trama, ordito), `triangles: Vec<[u32; 3]>`, `vertex_edge` (`NO_EDGE` dentro), `vertex_frac`, `edge(e) -> &[u32]` con `counts[e] + 1` vertici in ordine, `mirrored_edge(e)`; per la piega `mirror`, `mirrored_from`, `first_half`; `write_mirrored(&mut out)` per la copia in specchio; `area()`.
- Ordine dei vertici: bordo, reticolo, raffinamento, poi le immagini. Triangoli antiorari visti dal dritto: area negativa in `rest`, positiva in `fabric`, anche per metà riflessa e copia (coerente con il verso chiesto da T08).
- `MeshError`: `Malformed`, `Fold(FoldError)`, `Crossing { edges }`, `TooFine`; l'uscita resta vuota.
- **Da T02 servono:** un conteggio di segmenti ≥ 1 per ogni tratto (anche piega e bordi liberi), uguale sui due lati di una cucitura e sui due labbri di una pince. Le coppie si fanno **per indice** (vertice `k` con `k`, o `n − k` se `reversed`, e sempre per i labbri), non ricalcolando le frazioni dalle posizioni: la frazione del secondo labbro è nominale.
- **Pince:** i due labbri sono campionati insieme; dove il contorno li salda restano due vertici distinti nella stessa posizione. **Piega:** metà triangolata e riflessa sul `FoldLine`, vertici della piega condivisi.
- **Per T03:** i `CentreKind` per tratto non sono pubblici (il test li ricava da `PatternEdgeKind` della vista): serve un accessore. Test sui contorni veri in `mou-core/tests/sim_mesh_golden.rs` (`mou-sim` è dev-dependency di `mou-core`; i conteggi lì sono la media dei due lati, in attesa di T02).

**Scostamenti dal piano (accettati, coordinamento).** Niente `spade` (alloca a ogni inserimento): Delaunay vincolata scritta in `mesh.rs` (Lawson, vincoli alla Sloan, predicati `robust`); `spade` tolto da `mou-sim`. Raffinamento al bordo: circocentri fino a 30° nella fascia tra bordo e reticolo, senza dividere il bordo (+0,3% di vertici). Diagonali: a scacchiera di default (valenza 4/8), `Diagonals::Same` dà valenza 6: **T05 ha misurato che a diagonali uguali la tela appesa si allunga meno (2,5% contro 4,0% a 15 sotto-passi): lo decide T07.**

**Numeri** (vertici / triangoli del capo indossato, 38 / 44 / 54): `abito` 10.969/20.750 · 11.894/22.536 · 13.912/26.464; `gonna-ruota` 8.077 · 8.717 · 9.955 vertici; `corpetto-manica` 4.082 · 4.615 · 5.385; `gonna-piega` 6.098 · 7.003 · 8.667; `corpetto-piega` 2.558 · 2.897 · 3.601. Angolo minimo 30,0°, lato più corto 6,0 mm; `sim/mesh_piece_5k` 1,95 ms (budget 10); zero allocazioni al secondo giro; stessi byte.

**Limiti.** Il criterio d'area 1e-6 vale contro il bordo ricampionato; contro il contorno originale l'area differisce fino a 6e-4 e il bordo dista fino a 0,93 mm (giromanica). Un tratto molto più corto dei vicini lascia triangoli poveri (12° su 1,4 mm; nei golden il tratto più corto è 45 mm). `scripts/checks/bench.mjs` non conosce il gruppo `sim` (lo aggiunge T06). `mou-sim` non ha `tracing`: gli span delle fasi (`drape.build`, …) stanno in `mou-core` (T03).

## Da T02 — coppie di cucitura e cordoni (2026-11-22; `3a962b9`, `244e8b0`, `cb19acc`, `61a8904`)

- **Firme** (`mou-sim/src/sew.rs`): `SewPiece<'a> { outline: &PatternPiece, centre: &[Option<CentreKind>], gather: &[f64], copy: bool }` nell'ordine dei pezzi della tabella (`seam_pieces()`); `edge_counts(pieces, seams, step_mm, &mut EdgeCounts)` e `EdgeCounts::of(piece) -> &[u32]` (va in `MeshInput::counts`); `sew(pieces, meshes, seams, &mut Sewing)`; `Sewing { links: Vec<cpu::Link>, source, pairs, piece_first, copy_first, vertices, unsewn, unpaired }` con `pair_links()`, `cord_links()`, `set_start(&[Vec4])`; costanti `OPEN`, `CORD`, `NO_COPY`.
- **Indice globale dei vertici del capo:** pezzo `p` da `piece_first[p]` con tutti i vertici del suo `SimMesh` (le due metà se è sulla piega); se `copy`, la copia in specchio segue da `copy_first[p]` con gli indici di `write_mirrored`; `vertices` è il totale.
- **Conteggi:** un tratto da solo ha `segments(lunghezza, passo)`; i due lati di una cucitura hanno il conteggio del lato stampato **più corto** (il lato arricciato ha segmenti più lunghi: 14 mm su `corpetto-manica`); il bordo-cordone è contato sulla lunghezza stampata.
- **Casi:** gemelli e `Open`: vertice `k` con `k` della copia (o tra le due metà se il pezzo è sulla piega senza copia), `source = OPEN` per i centri aperti; pince: `k` con `n − k`, l'apice è un vertice solo; pince a V: conteggio della gamba corta, differenza distribuita (solo un test a mano: nessun golden ne ha una); angoli: un vertice sta in una coppia per ogni cucitura che finisce lì (al più 2 nei golden); un pezzo a taglio singolo cucito a una coppia in specchio lascia la copia senza compagna (`unpaired`).
- **Coppie per capo (38 / 44 / 54):** `abito` 436 / 457 / 495 (2 gemelli); `corpetto-manica` 300 / 319 / 341 (34–35 di `Open`; cordoni 92 / 104 / 114); `gonna-ruota` 165; `corpetto-piega` 198 / 208 / 227; `gonna-piega` 228 / 226 / 225. Nessuna cucitura in `unsewn`, nessun lato in `unpaired`. `sim/sew_abito` 4,2 µs (budget 2 ms).
- **Per T03:** `gather[e]` è il rapporto solo dei bordi liberi con "Arriccia" (`from_mm / to_mm` della vista), non `fullness`: un orlo svasato non ha cordone; controllare `unsewn` e `unpaired` dopo `sew`. **Per T04:** `rest0` delle coppie è 0 finché non si chiama `set_start(posizioni)`; i cordoni hanno già `rest0` = corda e `rest1` = corda / rapporto. **Per T06:** in `links` prima le coppie ordinate per `(a, b)` con `a < b`, poi i cordoni, non colorati; `source` è parallelo a `links` e va permutato insieme.
- **Soglia abbassata:** in `sim_mesh_golden.rs` `MIN_DEG` da 28 a 24: il lato arricciato a segmenti lunghi dà 25,0° su `corpetto-manica` (0,02% degli angoli sotto 30°, nessuno sotto 20°: il criterio del piano resta rispettato). Con rapporti grandi (×3 e oltre) il bordo lungo diventa grossolano: nessun golden lo misura.

## Da T06 — colori e impacchettamento (2026-11-22; `c0a0d32`, `b4226d2`, `b1f808e`, `409c380`, `baf0ca3`, `d74b775`)

- **Firme** (`mou-sim/src/{color.rs,pack.rs}`): `Coloring::color(vertex_count, stride, vertices, ColorOrder, rounds)` con `order()`, `offsets()`, `colors()`, `color_group(c)`; `reverse_groups(...)`; `ROUNDS_NONE`, `ROUNDS_COMPACT` (= 2), `MAX_COLORS` (= 64). `pack(&PackInput, &mut PackWorkspace, &mut Garment)`; `PackInput { pieces: &[PackPiece { mesh, piece }], positions: Positions::{F32 | Xyz | F64}, metric0: Metric::{Paper | F32 | F64}, links, tri_order, tri_rounds }`; `Garment` con `bytes() -> GarmentBytes` (12 `&[u8]`), `cloth() -> cpu::Cloth`, `state() -> cpu::State`, `link_source`, `vertex_base`, `triangle_base`; `vertex_bases`, `write_normals`, `uniform_bytes`, `RestVertex`, `PASSES`, `MAX_STORAGE_BUFFERS`.
- **Passata → buffer di storage letti / scritti** (al più 6, limite 8): predict: pos, vel → pos, vel, disp (3) · strain per colore: pos, disp, indices, tri_rest, tri_order → pos, disp (5) · strain_gather (Jacobi): pos, indices, tri_rest, vert_tri_offsets, vert_tri_entries → delta (6) · bend: pos, hinges, vert_hinge_offsets, vert_hinge_entries → delta (5) · apply: pos, disp, delta → pos, disp (3) · links per colore: pos, disp, links → pos, disp (3) · collide: pos, disp + texture SDF → pos, disp (2) · velocity: disp → vel (2) · normals: pos, indices, vert_tri_offsets, vert_tri_entries → normals (5).
- **Colori:** first fit. Reticolo puro: 6–7 a diagonali uguali, 8 a scacchiera. Sui sette golden × 3 taglie: 11–12 a scacchiera, 9–11 a diagonali uguali; gli ultimi 2–3 colori hanno 1–100 triangoli ma ognuno è una passata per sotto-passo. Con `ROUNDS_COMPACT` (due giri di greedy iterato) al massimo 10 a scacchiera e 8–9 a diagonali uguali.
- **Per T07, tre leve non decise:** `tri_order` (`Ascending` / `Descending`, o `reverse_groups` per alternare a ogni sotto-passo: `Descending` dista 0,33–0,41 mm dopo 10 sotto-passi su 1,49 mm di caduta), `tri_rounds`, `Diagonals`.
- **Confronto con gli appoggi di T05:** con `ROUNDS_NONE` e ordine ascendente tutti i buffer sono uguali byte per byte e posizioni e velocità identiche al bit dopo 10 sotto-passi; `cpu.rs` non è toccato.
- **Per T03:** i link vanno in indici di capo (`vertex_bases`); posizioni e `metric0` di T04 sono per pezzo e si concatenano nell'ordine dei pezzi; `Garment.positions` è `[f32; 4]` (allineamento 4): `Sewing::set_start` vuole `&[Vec4]` e un `cast_slice` può fallire per allineamento; `rest.uv` è `SimMesh::fabric`; `piece` lo sceglie il chiamante. **Per T09:** `links` può essere vuoto (un buffer di 0 byte non si crea); `vel`, `disp`, `delta` non sono impacchettati: si azzerano; `tri_colors` e `link_colors` sono intervalli di dispatch, non buffer. **Per T10:** il riferimento è `write_normals` (somma dei prodotti vettoriali nell'ordine di `vert_tris`, ripiego +Y sotto 1e-12, `w` = 0). **Per T13:** `pos.w` è 1/area nodale da `inv_area` in f32; nessuna cerniera attraversa una cucitura.
- **Numeri:** `sim/pack_25k` 1,87 ms (budget 20; 26 mila vertici, 5 pezzi); zero allocazioni al secondo giro; stessi byte. `scripts/checks/bench.mjs` conosce il gruppo `sim` (la ri-esecuzione contro la baseline non è stata esercitata). **Per T04:** il target del suo benchmark va aggiunto in `ID_TARGETS` di `bench.mjs`.

## Da T04 — posa iniziale e metrica di partenza (2026-11-22; `1093911`, `2fc85f9`, `caaef9e`, `50c07c0`, `ecc5c3b`, `5a43c9d`)

- **Firme** (`mou-sim/src/place.rs`): `place_piece(&PlaceInput, &mut PlaceWorkspace, &mut Placed) -> Result<PlaceStats, PlaceError>`; `PlaceInput { mesh: &SimMesh, outline: &PatternPiece (finale), base: &PatternPiece (prima di orlo e apertura), piece: &PieceMesh, flat: &FlatPiece, positions, normals, offset_mm }`, `OFFSET_MM = 2`; `Placed { positions: Vec<[f32; 3]>, metric0: Vec<[f32; 3]> }` nell'ordine di `SimMesh`, `write_mirrored` per la copia (x negata, g_uv negato); `PlaceStats { identity, darts, passi, flipped, outside, area_min, side_min, side_max, fold_off_mm }`; errori `Mismatch`, `Frame`, `NotFinite`, `NotSolved`.
- **Scostamenti da D61 (accettati, coordinamento):** due mappe armoniche su un poligono convesso comune (inscritto in un cerchio, lati = tratti tra spigoli veri), composte, invece di una sola sul contorno base: la mappa diretta ribaltava 140 triangoli sulla gonna allungata con pince e circa 100 sulla ruota. Pince cucite prima della mappa (i due labbri sono un'incognita sola: la pince parte chiusa). Ogni vertice di bordo va a pari frazione della linea 3D del suo tratto, senza passare dall'appiattimento: le cuciture condivise partono chiuse. `metric0` di un pezzo non aperto è (1, 0, 1) al bit; di un pezzo aperto è la metrica della posa 3D (parte senza tensione). La distanza iniziale delle coppie la ricava `Sewing::set_start` dalle posizioni impacchettate.
- **Numeri** (5 golden a specchio × 38/44/54): sulla superficie di lavoro entro 0,0001 mm; con i 2 mm, da 0,02 a 2,00 mm dalla superficie (minimo nelle pieghe concave dell'ascella); coppie su linee condivise, labbri e centri a 0,00000 mm; nessun NaN, nessun triangolo ribaltato. Sotto la pelle: 0 ovunque tranne la 54 di `corpetto-manica` (8 vertici, 0,80 mm) e `abito` (4, 0,76 mm). `sim/place_abito` 6,4 ms (budget 20); zero allocazioni al secondo giro; stessi byte.
- **Triangolo più schiacciato (area / lato):** `gonna-piega` ×0,19–0,21 / ×0,30; `gonna-ruota` e `abito` ×0,014–0,018 / ×0,046–0,054 (i 540 mm della ruota partono su una fascia di 40: l'area deve crescere di circa 60 volte, e lo schiacciamento non è uniforme lungo il raggio); `corpetto-manica` ×0,36–0,55.
- **Dove non regge, per T07 e T20 (ripiego R3):** la ruota (sopra); sulla manica alcuni triangoli partono stirati fino a ×1,32 accanto ai tratti che non cambiano lunghezza (×1,35 sulla gonna 54 accanto alla pince): `side_max` > 1 vuol dire triangoli che devono accorciarsi; uno spigolo dentro un tratto non diventa spigolo del poligono; nei pezzi non aperti i triangoli di bordo partono con una piccola tensione lungo il bordo.
- **Per T03:** le normali si ottengono con `PieceMesh::positions(topo, body.normals(), ..)`; `outline` e `base` vanno passati **assestati** (con un contorno d'anteprima esce `PlaceError::Frame`); i vertici della piega sono messi a x = 0; nessun accessore aggiunto a `mou-pattern` né mancante. Appoggio per i test sui capi veri: `crates/mou-core/tests/common/sim_garment.rs`.

## Da T10 — normali in compute (2026-11-25; `d5e1116`, `a4c8b8f`, `c02fdba`)

- **Firme** (`mou-sim/src/gpu/normals.rs`, feature `gpu`; shader `shaders/normals.wgsl`, entry `normals_main`, `@workgroup_size(64)`): `Normals::new(&wgpu::Device) -> Normals` (pipeline e layout, una volta per device); `Normals::bind(&self, &Device, &NormalsBuffers, vertex_count: u32) -> Result<NormalsBindings, NormalsError>` (il bind group: a ogni buffer nuovo, mai nel frame); `Normals::encode(&self, &mut CommandEncoder, &NormalsBindings, Option<wgpu::ComputePassTimestampWrites>)` (una passata `sim.normals`, un dispatch, non crea nulla). `NormalsBuffers { positions, indices, vert_tri_offsets, vert_tri_entries, normals: &wgpu::Buffer }`; `NormalsError::{Empty, TooManyVertices, BufferTooSmall}`; `LABEL` = `"sim.normals"`, `WORKGROUP_SIZE` = 64, `MAX_VERTICES` = 65 535 · 64.
- **Per T09:** il modulo non possiede buffer. Tutti e cinque vogliono `STORAGE` (gli usi di `ClothBuffers` di T08 bastano per pos, normals, indices). I buffer possono essere più lunghi del capo: `positions` e `normals` sono legati per `vertex_count` elementi esatti e `vert_tri_offsets` per `vertex_count + 1`, quindi oltre il capo nulla è letto né scritto; `indices` e `vert_tri_entries` sono legati interi (le righe dicono cosa si legge) e non possono essere vuoti. Capo senza vertici: `Err(Empty)`, la passata si salta. `bind` va rifatto quando cambia un buffer **o** `vertex_count`. Timestamp: `normals.encode(encoder, &bindings, timers.compute_pass(normals::LABEL))`; la passata conta per uno in `GpuTimers::new(gpu, max_passes)`. La passata va dopo l'ultimo sotto-passo, nello stesso encoder; le normali impacchettate (`Garment.normals`) vanno comunque caricate alla creazione, per i frame in cui la simulazione non gira.
- **Per T13:** 5 buffer di storage, un solo gruppo (0), binding 0–4 nell'ordine pos, indices, vert_tri_offsets, vert_tri_entries, normals; `arrayLength(&normals)` è il numero di vertici (legame a misura) e ferma le invocazioni in più dell'ultimo workgroup: lo stesso schema vale per le passate per vertice (`strain_gather`, `bend`, `apply`). La passata è un gather: niente colori. Appoggi riusabili in `mou-sim/tests/gpu_common/mod.rs`: `gpu_or_skip()` (device con i limiti di default di WebGPU e `TIMESTAMP_QUERY` se c'è), `read(gpu, buffer)`, `PassTimer` (due timestamp, resolve in un command buffer suo: su Metal quello registrato con la passata legge una fine vecchia), `NormalsSet`.
- **Confronto con la CPU** (Metal, Apple M6): scarto massimo per componente 1,2e-7 sul reticolo ondulato (3.266 vertici, due tipi di diagonali), 1,8e-7 sul capo di quattro pezzi cuciti dalla triangolazione (4.552 vertici, uno specchiato e uno sulla piega), 1,5e-7 sul reticolo da 50.451; tolleranza 1e-4. Ripiego +Y uguale al bit per vertice isolato, triangolo ridotto a un punto, a un segmento, e triangolo più il suo rovescio. Stessi byte su due esecuzioni. **Limite:** somme che su CPU si annullano esattamente solo per aritmetica (non per coincidenza di punti) possono lasciare su GPU un residuo sopra 1e-12 se il backend contrae prodotto e somma (FMA): su Metal non è successo nei casi provati, altrove non è provato; il proptest usa coordinate intere piccole, dove i prodotti sono esatti.
- **Numeri:** `gpu/sim_normals` 0,03–0,05 ms per 50.451 vertici e 100.000 triangoli (budget 0,5), mediana di 120 frame, con altri autori che compilavano; esempio `cargo run -p mou-sim --features gpu --release --example sim_normals`, letto da `scripts/checks/bench.mjs` (passo 3c, come `main_cloth`). Registrare la passata costa 4 blocchi di heap interni a wgpu, uguali con 9 o 50.176 vertici (`gpu_normals_no_alloc.rs`). I test GPU girano solo con `--features gpu`: `cargo test --workspace` non li compila finché `mou-core` non accende la feature (T09).

## Da T03 — scena del capo (2026-11-25)

- **Nodo** `mou-core/src/scene/drape.rs`, `Scene.drape: DrapeScene` (in `mou_core::scene`: `DrapeScene`, `DrapeInput`, `DrapeStatus`, `DRAPE_SLICE_MS`). `mou-sim` è dipendenza vera di `mou-core`, senza `gpu` (`policy` invariata: sim sotto core).
  - `DrapeScene::update(&DrapeInput { body, pattern, on, curves_done, clock })`; `status() -> DrapeStatus::{Off, Preparing, Ready, Failed(DrapeUnavailable)}`; `garment() -> Option<&mou_sim::pack::Garment>` (solo `Ready`; i byte con `Garment::bytes()`); `revision() -> u64` (0 prima del primo capo; cresce se i byte cambiano o se la posa è richiesta di nuovo); `pending()`, `request_pose()`, `forget_meshes()` (test e benchmark), `builds() -> (capi finiti, pezzi triangolati)`, `sewing()`, `pieces()` (ordine dei vertici: pezzo, poi la sua copia).
  - Catena: `edge_counts` → per pezzo `mesh_piece` (+ `write_mirrored`) → `sew` → per pezzo `PieceMesh::positions` (superficie e normali) + `place_piece` (+ `Placed::write_mirrored`) → `Sewing::set_start` → `pack`. `RestVertex.piece` = `PieceId.0`, uguale per pezzo e copia.
  - Costanti per T07: `DRAPE_DIAGONALS = Alternate`, `DRAPE_TRI_ORDER = Ascending`, `DRAPE_TRI_ROUNDS = ROUNDS_COMPACT`; passo `STEP_MM`, `OFFSET_MM`.
- **Quando:** timbro = (revisione della vista del tavolo, revisione del corpo); si costruisce solo se `PatternScene::settled()` (nuovo: attivo, nulla in lavoro, nessuna anteprima, taglio corrente o tavolo vuoto) e nessuna curva in ritardo. Un pezzo si ritriangola solo se cambiano al bit contorno aperto, conteggi o centri; posa e impacchettamento sempre. Con "Addosso" acceso il tavolo si aggiorna in Corpo, Pezzi, Cartamodello; in Linee il motore non tocca il capo.
- **Accessori nuovi in `PatternScene`:** `centre_kinds(id) -> Option<&[Option<mou_pattern::outline::CentreKind>]>` (per tratto del contorno aperto; vuoto senza centri) e `settled()`. Il test controlla che i tipi coincidano con quelli derivati dalla vista.
- **Protocollo:** `setWorn on` → `preparing` → `still` (tappa A: nessun `falling`); `redrape` solo da `still`/`falling` → `preparing` e posa nuova (revisione +1 anche a byte uguali); acceso di nuovo = posa nuova. `DrapeUnavailable`: tolto `notBuilt`; nuovi `noPieces`, `notSewn` (un pezzo non si triangola, `unsewn` non vuoto o `unpaired` > 0), `notPlaced`; restano `deviceLimits`, `deviceLost`. L'interruttore resta voluto: quando il tavolo torna valido il capo arriva da solo. `Engine::drape_view()`, `Engine::drape_pending()`; `settle()` aspetta anche il capo.
- **Per T09:** in `app.rs`, dopo `update_graph`, se `scene().drape.revision()` è diversa dall'ultima caricata e `garment()` è `Some`, ricreare (capacità che cresce) o riscrivere i buffer da `Garment::bytes()` e azzerare `vel`/`disp`/`delta`; con `garment()` `None` (spento, in preparazione, non disponibile) `Renderer::set_cloth(None)`. Spento → acceso dà sempre una revisione nuova: ricaricare anche se i byte sono gli stessi. In Linee lo stato resta quello di prima: nascondere il capo lì è di `app.rs` (`interaction().mode`). `deviceLimits`/`deviceLost` li deve produrre T09: oggi `Engine` non ha un setter; serve aggiungerlo (lo stato `drape` è in `Engine::drape`).
- **Per T17:** la macchina degli stati è in `Engine::update_drape` (mappa `DrapeStatus` → `DrapeState`, oggi `Ready` → `still`); il sonno e `falling` vanno lì. Il timbro non contiene ancora la revisione della pelle (`skin`): con l'SDF va aggiunta.
- **Numeri** (release, M-series): abito 44 da zero 10,0 ms (`scene/drape_build_abito`, budget 150), 11 fette con orologio, la peggiore 3,3 ms al benchmark e 4,9–5,3 ms con altri test in parallelo (cap 6); l'unità più lunga è la posa della gonna (non divisibile senza toccare `place.rs`). Vertici: abito 10.969 / 11.894 / 13.912 (38/44/54), gonna-ruota 8.077–9.955, corpetto-manica 4.060–5.333; 10 colori ovunque con `ROUNDS_COMPACT`. A regime e alla ricostruzione con buffer cresciuti zero allocazioni (`drape_no_alloc.rs`). Regola 2: proptest di `tool_edit.rs` con `Worn`/`Redrape` e capo acceso dall'inizio, 400 casi verdi (85 s in release).

## Da T07 — sonde: rigidezza, crescita, mani, blocco (2026-11-25; `6e64794`, `f7b17f5`, `d7beb2b`, `74694d4`, `4055da9`, `331b2c9`)

**Come si rilanciano** (tutte `#[ignore]`, in release, `--ignored --nocapture`): `-p mou-core --test sim_probe` (`stiffness_of_the_wheel_skirt` 3 min, `growth_of_wheel_and_sleeve` 2 min, `gaps_of_hands_and_forearms` 10 s); `-p mou-sim --test probe_block`, `--test probe_weak`. Solver di riferimento su CPU, Tela, pelle interrogata con la BVH (segno dalla normale interpolata, portata 30 mm), 8 s simulati dalla posa di T04 con crescita e chiusura in 1,5 s. Stessi numeri a ogni lancio. Tutto **misurato**, salvo dove è scritto "presunto".

**Fuori dalle regole, ma è il dato più pesante: la vita della gonna a ruota non regge.** La gonna non ha cintura e nulla la tiene: sta su per fianchi e attrito, come nel prodotto. In **nessuna** combinazione resta in vita: il bordo vita (721 mm sulla carta, parte a y 1026) scende sui fianchi e si apre. A 10 mm: 15 sotto-passi cade a terra; 20: 161–184 mm più in basso, lungo ×1,28–1,34; 30: 122 mm, ×1,19; 60: 64 mm, ×1,11. A 15 mm: 140 / 121 / 87 / 55 mm, ×1,22 / 1,18 / 1,14 / 1,09. È R1 lungo il giro vita: la forza che un vincolo regge in un sotto-passo vale circa spostamento / dt², e sul bordo vita pesa tutta la gonna. Senza attrito cade subito (l'attrito è ciò che la tiene). Con il bordo vita fermo dove nasce (diagnosi, `pin_top`) i triangoli oltre il 20% scendono da 448 a 1 (20 sotto-passi) e a 0 (30). La regola 1 non lo misura; i triangoli oltre il 20% della regola 2 sulla gonna vengono da qui.

**Regola 1 — rigidezza** (gonna a ruota 44; allungamento = media, su anelli di 10 mm dalla vita all'orlo, dello stiramento lungo la linea vita→orlo; vale solo a capo fermo, nessun vertice sopra 10 mm/s dopo 8 s):

| Passo, diagonali | Schema | 15 | 20 | 30 | passate / frame |
| --- | --- | --- | --- | --- | --- |
| 10 mm, scacchiera (8.717 v, 11 colori) | colori | cade | **+2,63%** | +1,24% | 255 / 340 / 510 |
| 10 mm, uguali (10 colori) | colori | cade | **+2,14%** | +1,04% | 240 / 320 / 480 |
| 15 mm, scacchiera (3.917 v, 11 colori) | colori | **+2,12%** | +1,30% | +0,70% | 255 / 340 / 510 |
| 15 mm, uguali (10 colori) | colori | +1,78% | +1,12% | +0,63% | 240 / 320 / 480 |
| 10 e 15 mm | Jacobi | cade | cade | cade | 120 / 160 / 240 |
| 10 mm, bordo vita fermo (diagnosi), scacchiera / uguali | colori | +4,39 / +3,49% | +2,52 / +2,03% | +1,17 / +0,97% | — |
| 15 mm, bordo vita fermo, scacchiera | colori | +1,85% | +1,12% | +0,55% | — |

Leve di T06, a 10 mm e colori: `Descending` come `Ascending` (+2,53 / +1,20% a 20 / 30; a 20 non è fermo dopo 8 s). `ROUNDS_COMPACT`: un colore in meno, allungamento uguale (+2,64 / +1,25%; con diagonali uguali 9 colori, +2,14 / +1,04%); a 20 non è fermo dopo 8 s (17–29 mm/s), a 30 sì. **`reverse_groups` a ogni sotto-passo: il capo cade** a 15, 20 e 30, e anche il telo scivola via dalla palla: l'oscillazione di periodo 2 dello spostamento supera la soglia dell'attrito statico. L'anello di 10 mm che si allunga di più: +7,5…+14% (+1,5…+11% a vita ferma); quale sia non è stato guardato.

**Scelte fissate dalla regola 1** (la più economica entro il 2%, per passate e poi per vertici): **colori, 15 sotto-passi, passo 15 mm, diagonali uguali, ordine ascendente fisso, `ROUNDS_NONE`**: +1,78%, 240 passate per frame, 3.917 vertici. A 10 mm la più economica è diagonali uguali + `ROUNDS_COMPACT` a 30 sotto-passi: +1,04%, 450 passate. R1 **non scatta** secondo la regola scritta. Da sapere prima di T13: con la scelta della regola la vita sta 140 mm più in basso, aperta ×1,22, con 100 triangoli oltre il 20%; le diagonali uguali fanno pendere diversamente i due sbiechi (sotto, punto 1); `ROUNDS_COMPACT` a 15 mm non è misurato.

**Regola 2 — crescita: non passa, scatta R3.** Riposo = nessun vertice sopra 10 mm/s per 30 frame dopo la crescita (soglia scelta da me prima di misurare: il piano non la dà).

| Capo 44 | Sotto-passi | Riposo (≤ 5 s) | Sotto la pelle | Fili oltre il 20% | Altro |
| --- | --- | --- | --- | --- | --- |
| gonna-ruota, 10 mm | 15 / 20 / 30 | > 8 / 7,7 / 7,2 s | 1 (0,01 mm) / 0 / 0 | 641 / 448 / 129 | a 5 s: massimo 34–50 mm/s, media 3,7–7,1 |
| gonna-ruota, crescita in 3 s (R3) | 15 / 20 / 30 | > 8 / > 8 / 7,6 s | 1 (0,57 mm) / 0 / 0 | 484 / 409 / 111 | non migliora |
| gonna-ruota, bordo vita fermo | 15 / 20 / 30 | 7,4 / 7,7 / 7,1 s | 0 | 61 / 1 / 0 | la crescita da sola non aggroviglia |
| gonna-ruota, 15 mm uguali (regola 1) | 15 | 7,2 s | 0 | 100 | in 3 s: > 8 s, 93 |
| corpetto-manica, 10 mm | 15 / 20 / 30 | 4,6 / 4,1 / 4,2 s | 0 | 158 / 78 / 53 | una coppia resta aperta 7,8–8,9 mm |
| corpetto-manica, crescita in 3 s | 15 / 20 / 30 | 5,2 / 5,0 / > 8 s | 0 | 167 / 71 / 50 | non migliora |
| corpetto-manica, 15 mm uguali (regola 1) | 15 | 6,9 s (a 5 s: 842 mm/s) | 0 | 48 | coppia aperta 14,6 mm |

Cosa dicono le diagnosi sui ripieghi di R3: la durata a 3 s non serve (misurato). Sulla gonna i fili oltre il 20% vengono dalla vita che scende, non dalla crescita; il riposo oltre 7 s è l'orlo che oscilla dopo essere sceso di 540 mm: gli orli posati in geometria dovrebbero toglierlo (**presunto**: la posa geometrica non esiste ancora, è di T20). Sulla manica i fili oltre il 20% stanno nel corpetto lungo il giromanica (pezzi non cresciuti, `metric0` identità), tirati dal colmo arricciato: non è crescita, è il punto 2 sotto. La coppia che resta aperta è di una cucitura di 89 + 89 mm (**presunto**: le gambe della pince a V): il criterio 2 della milestone chiede 1 mm.

**Regola 3 — mani: R5 non scatta.** Alle nove taglie il varco mano–corpo (tronco e gambe) è 255–275 mm, avambraccio–corpo 105–132 mm (minimo 105,5 alla 54, a y 1096). Il passaggio più stretto in cui sta un vertice dei cinque golden a specchio in posa è 105–160 mm; nessun vertice sotto 15 mm. Misurato sulla posa, non sul capo drappeggiato.

**Regola 4 — blocco: non scatta.** Telo di 300 mm su palla di 60 e di 100 mm, passo 10 / 15, due tagli, 15 / 20 / 30: da 4 a 8 pieghe (avvallamenti ≥ 5 mm dell'anello a 140 mm; soglia di 4 fissata prima). Il controllo con i fili sugli spigoli del reticolo (il ripiego, emulato con link) dà lo stesso: 4–7 pieghe, stesse cadute. Ordito e trama restano per triangolo. Nei triangoli a contatto i fili arrivano a ×1,16–1,20 a 15 sotto-passi (×1,06–1,07 a 30).

**Le tre cose deboli di T05 — opzioni per l'architetto** (rimedi in `cpu::Tuning`, spento di default; `Tuning::OFF` è il solver di prima al bit, verificato contro il vecchio `cpu.rs` su 200 passi):

1. **Sbieco.** Con la mesh del prodotto (reticolo sul drittofilo, `mesh_piece`) il difetto non c'è: striscia di 550 mm, sbieco − dritto = da 0,0 a +0,5 mm a scacchiera, nei due versi (il tessuto da solo: +0,47); con sbieco 1e4: +4,4…+5,0 (vero +5,5). Lo 0,84–0,90 di T05 veniva dalle coordinate di tessuto ruotate su un reticolo fisso. Con **diagonali uguali** i due sbiechi differiscono: +3,3 e −0,6 mm a 15 sotto-passi, +2,1 e −0,1 a 20, +1,2 e +0,3 a 30. Opzioni: **A** nulla (costo zero); **B** sbieco risolto per ultimo (`shear_last`, nessuna passata in più): cambia meno di 0,5 mm e a 15 nel verso sbagliato. **Raccomando A**, e di pesare i 4 mm di asimmetria contro il colore in meno delle diagonali uguali.
2. **Cordone e arricciature.** Pannello appeso di 300 mm, cordone 1,6 (chiede ×0,625): il bordo arriva a ×0,86 / 0,84 / 0,80–0,83 (15 / 20 / 30); rapporto 2: ×0,79 / 0,78 / 0,69. A 20–30 sotto-passi non si ferma (vertici fino a 2,5–5,8 m/s). Sulla manica vera (20): cordoni a ×1,35 del loro riposo. Rimedio: fili più cedevoli in compressione (`compression`, una `select` nello stiramento e un float nello slot `pad` delle uniformi, nessuna passata). **A — ×0,001:** bordo a ×0,77 / 0,72 / 0,68 (rapporto 2: ×0,68 / 0,62 / 0,56), fermo ovunque (≤ 2 mm/s); sulla manica cordoni a ×1,14, fili oltre il 20% da 78 a 10, coppia aperta da 7,9 a 3,1 mm; costo: sulla palla la tela si schiaccia invece di piegarsi (anello ×0,98, fili fino a ×0,73; pieghe 5 come prima), 342 triangoli compressi oltre il 20% sulla manica. **B — ×0,01:** bordo a ×0,83 / 0,80 / 0,74, a 30 non si ferma (0,1–0,9 m/s); manica ×1,27, 28 fili, 6,6 mm; pieghe sulla palla intatte. Sulla vita della gonna nessun effetto. **Raccomando A**; nessuna delle due porta il bordo alla lunghezza del cordone: il resto è di T16 o va dichiarato.
3. **Piega.** Con Tela (8e3) non si vede: sbalzo di 100 mm 99,3–99,7 mm contro 99,2 a 480 sotto-passi; di 50 mm 46–48 contro 44. Si vede con i tessuti rigidi: 8e4, sbalzo 50 mm: 40 / 35 / 30 mm contro 21; 8e5, sbalzo 100: 90 / 86 / 77 contro 28. Tra 8e4 e 8e5 il solver rende quasi lo stesso a 15–30 sotto-passi (sbalzo di 100: 91–94 contro 77–90 mm). Reticolo a 45°: più rigido (8e4, 50 mm: 13,9 contro 21,1; Tela 35 contro 44). **A** nulla, e T21 tiene i preset dentro ciò che il solver rende, dichiarandolo (costo zero). **B** due passate di piega (`bend_passes`, +2 passate per sotto-passo): 8e4 a 50 mm 31 / 25 / 19; 8e5 a 100 mm 84 / 77 / 62; sulla palla con Tela 4–5 pieghe invece di 5–6. Avvertenza: misurata senza raddoppiare la cedevolezza, quindi dove domina la cedevolezza vale come rigidezza doppia. **Raccomando A** per la MVP (Tela è il default ed è giusta); B solo se Jeans e Lana devono sembrare rigidi.

**Da decidere (architetto), in ordine di peso:** (1) la vita che scende: più sotto-passi non basta (a 60 ancora 55–64 mm e ×1,09–1,11); la via più corta misurata è tenere fermo sul corpo il bordo da cui il capo pende (allora 15 mm / 15 sotto-passi dà +1,85%, 10 mm / 30 dà +0,97–1,17%); l'alternativa è il solver a due livelli di R1. (2) Se accettare 15 mm come esce dalla regola 1 o restare a 10 mm con 30 sotto-passi (450–510 passate per frame contro 240). (3) R3: quali ripieghi, visto che la durata non serve. (4) I punti 1–3 sopra.

**Non misurato:** nulla sulla GPU né in Chrome (R2 resta a T28); la posa geometrica degli orli; le taglie 38 e 54 per le regole 1 e 2; i tempi (22–125 ms per passo su CPU con otto prove in parallelo) non sono budget.

## Da T09 — stato GPU e fase `sim` (2026-11-26; `afd4345`, `7d13253`, `5321cb0`, `21d90bb`, `7c90902`)

- **Firme** (`mou-sim/src/gpu/state.rs`, feature `gpu`): `ClothState::new(&Device)` (pipeline delle normali, nessun buffer); `sync(&Device, &Queue, revision: u64, &Garment) -> Result<bool, StateError>` (nulla se la revisione è la stessa; scrive i 12 array di `GarmentBytes::all()` sul posto; ricrea un buffer solo se il capo non ci sta, potenza di due, minimo 16 byte; un array vuoto non crea buffer e quello di un capo precedente resta; rilega le normali solo se un buffer è nuovo o cambia `vertex_count`; in errore lo stato si svuota fino alla revisione successiva); `draw() -> Option<DrawBuffers { positions, normals, rest, indices, index_count }>`; `buffer(Slot) -> Option<&Buffer>` (`Slot` nell'ordine di `GarmentBytes::all`, `SLOTS` = 12); `encode_normals(&mut CommandEncoder, Option<ComputePassTimestampWrites>) -> bool`; `generation()` (cambia quando cambia un handle o un conteggio: chi ha dato gli handle li ridà); `revision()`, `vertex_count()`, `index_count()`, `capacity()`. Usi: `VERTEX_USAGES` (pos, normals, rest), `INDEX_USAGES`, `STORAGE_USAGES` (il resto); `app.rs` controlla a compilazione che contengano i `CLOTH_*_USAGES` del renderer. `check_limits(&Limits) -> Result<(), LimitsError { limit, needed, device }>`: buffer di storage per passata (il massimo di `PASSES`, oggi 6), `max_compute_workgroup_size_x` e `max_compute_invocations_per_workgroup` ≥ 64, un bind group; `storage_buffers_needed()`. Le dimensioni che dipendono dal capo (`max_storage_buffer_binding_size`, `max_buffer_size`, `MAX_VERTICES`) le controlla `sync` → `StateError::{Limits, Normals}`.
- **Engine:** `Engine::set_drape_blocked(Option<DrapeUnavailable>)`, `drape_blocked()`. Bloccato: il capo non si costruisce (`DrapeInput.on` falso) e, con "Addosso" voluto, lo stato è `unavailable` con il motivo; tolto il blocco il capo torna da solo. `App::new` lo mette a `deviceLimits` se `check_limits` fallisce (allora `ClothState` non si crea), `refresh_gpu_status` a `deviceLost`; un `sync` in errore mette `deviceLimits` (definitivo per la pagina).
- **`app.rs`:** `upload_cloth` nella fase `graph` dopo i pezzi: capo da disegnare = `drape.garment()` fuori da Linee e senza blocco; `sync` con `drape.revision()`; `set_cloth(Some(..))` solo se `generation` cambia o il renderer non aveva il capo, `set_cloth(None)` quando non c'è più. `ClothUpload { state, given, due }`. Fase `sim` (`encode_sim`, span `sim.encode`): passata `sim.normals` con la sua timestamp query, prima dell'`acquire`, nel frame che ha scritto il capo (`due`) e in ogni frame che disegna con il capo; inviata anche a bersaglio saltato (test `the_sim_passes_run_when_the_target_skips`). `App::cloth()`, `App::cloth_drawn()`. `SPAN_SIM_ENCODE` in `telemetry`. `mou-core` accende `mou-sim/gpu` con la sua feature `gpu`.
- **Per T13:** `vel`, `disp`, `delta` **non ci sono**: nessuna passata li legge prima del solver; aggiungerli in `ClothState` come slot per vertice a crescita (zero alla creazione; da azzerare con `queue.write_buffer` o `clear_buffer` a ogni revisione nuova, cioè anche "Rimetti addosso"), legati come le normali (a misura `vertex_count`). Il passo va in `encode_sim` prima delle normali, nello stesso encoder; `ClothState` è il posto per pipeline e bind group del solver (rilegare dove si rilegano le normali). I bind group si rifanno solo in `write` quando `fresh` o cambia `vertex_count`: tenere la stessa regola. `TIMED_PASSES` = 8: il renderer ne usa 1, le normali 1; con il solver servono più timer o una query per gruppo di passate.
- **Per T17:** oggi le normali girano in ogni frame che disegna il capo (0,016 ms sull'abito): a capo fermo (`still`) non servirebbero, ma il frame non disegna se nulla cambia, quindi il costo c'è solo con orbita e overlay. Con la caduta, `due` diventa "il capo si muove" (stato `falling`) e il frame deve essere richiesto anche senza altri cambi (`needs_redraw`): `App::frame` disegna solo se qualcosa è cambiato.
- **Visto a schermo:** nella tappa A dell'abito si vede il corpetto e, sotto la vita, la gonna a mezza ruota ancora sulla sua fascia di 40 mm (sboccia dalla tappa B). In modalità Corpo le **linee e i bordi dei pezzi si vedono attraverso il capo** (i pezzi sono disegnati dopo il capo, le linee con il loro bias di profondità): da decidere con T25 se con "Addosso" i pezzi e le linee del corpo si nascondono.
- **Numeri** (Apple M6, Metal, release, altri autori attivi): `headless` (ora indossa l'abito 44 di default, 11.894 vertici e 22.536 triangoli; `--bare` per il solo corpo) a 1280×720: `main` 0,231 ms (0,113 senza capo; budget 6), `sim.normals` 0,016 ms (budget 0,5), totale 0,248. `bench.mjs` controlla anche `sim.normals` dell'abito contro `gpu/sim_normals`. Allocazioni (`app_cloth_no_alloc.rs`): frame fermo con il capo 0; frame che orbita 114 blocchi con il capo e 78 senza, uguali al bit alle stesse chiamate fatte direttamente su wgpu (body, linee, pezzi e capo dell'app); il capo aggiunge 36 blocchi tutti dentro wgpu (28 la passata di calcolo nel frame, 8 il disegno; soglia 40 su Metal).
- **Nel browser** (`apps/web/e2e/cloth.spec.ts`, Chrome headless con WebGPU, motore vero, esempio "Abito"): con "Addosso" 3.754 + 3.696 pixel di tela sulle due metà, 145 + 199 prima (pelle calda, linee); spento sparisce; nessun errore di console né avviso WebGPU o WGSL: `normals.wgsl` gira in Chrome. `gpu/sim_normals` (esempio da 50.451 vertici) 0,053 ms.

## Da T07b — sonda: fettuccia e configurazione composta (2026-11-26; `bf2ceb1`, `41bf62d`, `f794190`, `0c8acff`)

**La regola 5 fallisce alle tre taglie: scatta il solver a due livelli (R1) e T13 aspetta.** Falliscono anche la 6 e la 7. Tutto **misurato** sul solver di riferimento su CPU, salvo dove è scritto "presunto"; nulla sulla GPU. Stessi numeri a ogni lancio (rilanciata la 5: uguale).

**Come si rilanciano** (`#[ignore]`, release, `--ignored --nocapture`): `-p mou-core --test sim_probe` con `waist_of_the_wheel_skirt_with_the_tape` (regola 5, 15 s), `warp_of_the_dress` (6, 25 s), `sleeve_with_the_tape` (7, 12 s); `-p mou-sim --test probe_band` (sintetico, 16 s). Configurazione di D82: 15 mm, diagonali uguali, ascendente, `ROUNDS_NONE`, 15 sotto-passi a colori, compressione ×0,001, Tela, 8 s dalla posa di T04, pelle con BVH. Le soglie sono costanti nelle sonde e non sono state toccate.

**Firme** (`mou-sim/src/cpu.rs`):
- `Band { first: u32, count: u32, rest0: f32, rest1: f32 }`, 16 byte, `Pod`. **Scostamento da D76, che dice un solo `rest`:** la lunghezza ora vale `rest0 + ramp·(rest1 − rest0)`, come per un `Link`; su un bordo libero normale `rest0 = rest1 =` carta, sul giro di un cordone `rest0` = carta e `rest1` = carta / rapporto (le somme dei suoi pezzi di cordone). Con un riposo solo la fettuccia del cordone chiederebbe ×1/1,6 dal primo sotto-passo.
- `Cloth::bands: &[Band]`, `Cloth::band_vertices: &[u32]` (i giri uno dopo l'altro), `BAND_JUMP = 1 << 31` sull'indice del vertice da cui il passo al successivo attraversa una cucitura. `Cloth::check` rifiuta (`ClothError::Band`, `Length("bands")`, `Index("bands")`): giro fuori dalla lista, meno di 3 vertici, un vertice due volte o in due giri, due salti di fila. `Garment::cloth()` dà giri vuoti: li riempie T06b (e aggiunge la passata a `pack::PASSES`, non toccata).
- `cpu::bands(state, cloth, uniforms)`: dopo `links`, prima di `collide`. Un'invocazione per giro, due camminate: la prima scrive in `delta` il gradiente (xyz) e la massa inversa con cui il vertice si muove (w), somma lunghezza e denominatore; la seconda applica. Buffer: `pos`, `disp`, `delta`, `bands`, `band_vertices` (5). Uniformi lette: `ramp`, `alpha_link`. Nessuna allocazione (`cpu_no_alloc.rs` ha una fettuccia tesa). `∇_k C = t_{k−1} − t_k` (la svolta del giro al vertice), `Δλ = −C / (Σ w|∇C|² + α̃)`, solo se `C > 0`.
- **I salti:** il passo tra due vertici cuciti conta quanto il riposo del suo link, cioè non entra né nella somma né in `L0`, e la sua direzione non si prende mai (due vertici cuciti stanno a distanza di rumore). I due vertici si risolvono come un corpo solo: stesso gradiente (il lato che arriva al primo meno quello che lascia il secondo), massa inversa `w_a·w_b / (w_a + w_b)`, contata una volta. Così la fettuccia non apre la cucitura (sintetico: 0,01–0,03 mm) e le correzioni di un giro sommano a quantità di moto nulla (proptest).
- `Settings::compression` (1 = spento; `COMPRESSION_SOFT` = 1e-3 è D79), `Uniforms::compression` al posto di `pad` (offset 60). **I byte delle uniformi di default cambiano lì da 0,0 a 1,0**; lo shader dello stiramento fa una `select` su `C < 0`. `Tuning::compression` non c'è più; `Tuning` ha in più `link_passes`, `bands_last`, `band_step` (solo sonde).
- **Al bit:** senza giri e con compressione 1 il solver dà gli stessi byte di `e3b2091` (confronto una tantum con il vecchio `cpu.rs`: 2 tagli × 2 schemi × compressione 1 e 0,001 × 15 e 20 sotto-passi, 200 passi con link e palla); resta nei test che una fettuccia lenta non cambia un byte (`cpu_bands.rs`, 8 test, 2 proptest).

**Regola 5 — vita, gonna-ruota: FALLISCE.** Il giro vita (fatto a mano da `worn.top`: 40 / 48 / 62 vertici, 3 cuciture attraversate e una piega) misura sulla carta 599,9 / 720,5 / 941,7 mm.

| Taglia | Bordo vita (≤ carta + 13 mm + 1%) | Quota (entro 15 mm da "casa") | Regola 1 (≤ 2%) | Oltre il 20% (0) | A riposo |
| --- | --- | --- | --- | --- | --- |
| 38 | 726,5 mm, ×1,211 **no** | 940,5 (partiva a 1027,9); casa **non esiste** | +1,80% | 50 **no** | no: 13,8 m/s |
| 44 | 943,8 mm, ×1,310 **no** | 897,4 (da 1026,5); non esiste | +1,72% | 85 **no** | no: 24,1 m/s |
| 54 | 1106,8 mm, ×1,175 **no** | 875,2 (da 1025,0); non esiste | +1,22% | 99 **no** | no: 8,1 m/s |
| 44 senza fettuccia (controllo) | ×1,218 | 887,0 | +1,64% | 98 | sì, 7,5 s |
| 44, 20 sotto-passi (controllo) | ×1,196 | 946,4 | +1,12% | 27 | no: 23 m/s |

Con la fettuccia la vita scende come senza (87–150 mm) e in più non si ferma mai. Cosa si è visto, alla 44:
- **"Casa" non esiste.** Il giro del tronco è 721,2 mm a y 1027 (il minimo, dove sta la linea di vita) e cresce sopra e sotto; la carta è 720,5: la pelle a +2 mm è lunga almeno 733,8 mm ovunque. La fettuccia lunga quanto la carta è 10–13 mm più corta del posto dove la tela può stare, dal primo sotto-passo (il bordo parte a 730,9). La quota della regola 5 non si può valutare; il "+13 mm" della regola lo prevedeva per la misura, il vincolo no.
- **La pelle disfa la fettuccia.** Passata per passata, primo frame: `bands` porta il giro da 730,5 a 722,7 mm, `collide` lo riporta a 730,2, e il vertice torna dov'era. La fettuccia non tira su il bordo: lo preme sulla pelle.
- **Zigzag.** Dal frame 2 otto vertici attorno alla cucitura del centro dietro (dove il giro stacca dalla pelle, 6–7,6 mm) si scambiano di posto a ogni sotto-passo, 0,6–2,5 m/s; a fine corsa è tutto il giro (8–24 m/s il più veloce, 62 mm/s la media), ed è per questo che il bordo "misura" ×1,31.
- **Diagnosi** (non sono la D76 e non sono proposte; come il `pin_top` di T07): fettuccia lunga carta + 2π·2 mm: ×1,293. Vita tenuta ferma durante la crescita e poi lasciata: ×1,403 (senza fettuccia cade a terra). Tutte e due: ×1,402 / ×1,385 / a terra (38 / 44 / 54). Fettuccia dopo la pelle: ×1,311, 13 vertici sotto la pelle; dopo la pelle e più lunga: ×1,233 / 1,293 / 1,190. Risoluzione accorciata (al più un quarto di lato per sotto-passo, `band_step`): ×1,183 / 1,192 / 1,153, alla 38 a riposo in 6,7 s, cioè **come senza fettuccia**; con in più la lunghezza giusta, o dopo la pelle, uguale (×1,15–1,20). Nessuna variante tiene la vita.
- **Presunto, il perché.** (1) Dove la pendenza della pelle è sotto l'angolo d'attrito (tan < 0,4) la correzione della fettuccia verso l'interno e la spinta della collisione verso l'esterno si annullano con attrito pieno: il bordo non risale mai. I fianchi della 44 vanno da 721 a 903 mm di giro in 150 mm: pendenza media 0,19. Sulla palla del sintetico la pendenza è 1,37 e la fettuccia tiene. (2) Lo zigzag: un passo solo sul vincolo globale rovescia le ondulazioni corte quando l'eccesso che resta supera circa `2π²·lato²/L` (6 mm a 15 mm di passo, 2,7 mm a 10): con la collisione che rimette l'eccesso a ogni sotto-passo si resta sopra. Coerente con ciò che si vede, non dimostrato.

**Sintetico** (`probe_band.rs`: gonna di 200 mm, vita 720, su una palla di 140 mm; "casa" a 83,9 mm, nota in forma chiusa). Mezza ruota con una cucitura, parte dal suo cono: senza fettuccia il bordo si apre ×1,05–1,12 o cade; con la fettuccia +1,4…+4,0 mm (×1,002–1,006), 0,4–0,9 mm da casa, a 10 e 15 mm, 15 e 20 sotto-passi, compressione 1 e 0,001: **passa in tutte e 8**. Ruota intera, parte piatta e cade di 200 mm (un colpo sul bordo): a 15 mm passa (+2,7…+6,5 mm, 2–3 mm da casa); a 10 mm cade dalla palla in 3 casi su 4 anche con la fettuccia (il bordo passa da 738 a 1030 mm in dieci frame). La fettuccia regge un carico fermo su una pelle ripida, non un colpo a 10 mm.

**Regola 6 — abito 44: FALLISCE** (letta su tutti i pezzi; il corpetto è appeso alle spalle con la gonna attaccata). Ordito per pezzo, 15 sotto-passi: corpetto +6,13 / +6,59 / +6,52%, gonna +1,27 / +0,99 / +0,99%; 106 triangoli oltre il 20%; non a riposo (2,5 m/s con la fettuccia, 86 mm/s senza). **Ripiego, 20 sotto-passi: fallisce** ancora: corpetto +3,64 / +3,67 / +3,57%, gonna +0,73 / +0,58 / +0,56%, a riposo in 6,8 s, 38 oltre il 20%. Quindi due livelli. Se "pezzo appeso" vuol dire solo la gonna, l'ordito passa già a 15 (+1,27%), ma il capo non è a riposo. L'unico giro con fettuccia era lo scollo (400,1 mm, 3 cuciture): giromanica e orlo no.

**Regola 7 — corpetto-manica 44: FALLISCE** per fili e coppia. Riposo 4,23 s (sì); sotto la pelle 0 (sì); fili oltre il 20%: **3** (no); coppia più aperta **1,68 mm** (no), cucitura K, 89 + 89 mm, la manica cucita con se stessa (non le gambe di una pince, come presumeva T07); fondo ×1,002 del cordone (sì; senza fettuccia ×1,088: sul fondo la fettuccia funziona). Ripieghi misurati: cuciture due volte: 1,33 mm, **non chiude**; 20 sotto-passi: fili 0, coppia 1,07 mm; 20 sotto-passi e cuciture due volte: **passa** (0,81 mm, riposo 3,9 s). Costo della compressione: 266–375 triangoli compressi oltre il 20% (fino a ×0,57).

**Regola 8 — `ROUNDS_COMPACT` a 15 mm:** stesso esito su tutte e tre, ma perché falliscono tutte (gonna ×1,225 / 1,317 / 1,179; abito +6,53%; manica coppia 1,78 mm, fili 0 invece di 3). Alla lettera entra; la regola presumeva che 5–7 passassero: da ridecidere.

**Per l'architetto.** R1 a due livelli per la 5 e la 6. Per la 7: 20 sotto-passi più cuciture due volte è l'unica riga che passa (340 + 2 × 20 passate). La fettuccia serve dove è stata misurata utile: il fondo del cordone, e un bordo su pelle ripida.

**Per T06b** (visto costruendo i giri a mano; la sonda usa solo i tratti liberi di `worn.top` e i cordoni):
- `worn.top` prende anche tratti cuciti (la spalla): serve il tipo del tratto (`Free`); un tratto può essere insieme libero in alto e cordone.
- **Cuciture attraversate:** si salta dal capo di una catena al vertice a cui lo cuce una coppia, se è il capo di un'altra catena. In un angolo dove si incontrano due cuciture il vertice è in due coppie (tre vertici cuciti a due a due): si salta diritti a quello da cui il giro prosegue; due salti di fila sono rifiutati da `check`. Il centro lasciato aperto è chiuso da coppie `OPEN`: è un salto come gli altri.
- **Piega:** i vertici sulla piega sono condivisi tra le due metà, il giro ci passa senza salto; `mirrored_edge` corre al contrario. **Copie a specchio:** vertici distinti, un giro per lato (i due fondi manica) o lo stesso giro (la vita).
- **Bocche di pince:** non provate (la gonna a ruota non ne ha). I due labbri finiscono sul bordo e sono cuciti: è un salto; l'apice non è sul bordo.
- `rest`: la somma delle corde della mesh sulla carta (720,5 mm contro 721 stampati a 15 mm); per i cordoni `rest0` / `rest1` dei link.
- Catene che non chiudono (`Loops::open`): nei cinque capi provati nessuna, ma il caso va contato, non taciuto.

**Per T13** (quando riparte): la passata `bands` come sopra, 5 buffer, una invocazione per giro con due cicli sui suoi vertici; `delta` resta sporco dopo, come dopo ogni gather. La compressione è una `select` e un float già nel blocco. `link_passes` 2 costa 2 × colori dei link.

**Non misurato:** GPU e Chrome; i giri veri di T06b (giromanica, orlo); le taglie 38 e 54 per le regole 6 e 7; la posa geometrica degli orli (T20a); 10 mm sui capi veri.

## Da T07c — diagnosi: perché la vita non regge, e cosa la regge (2026-11-26; `ff1c9f1`, `90b3f8f`, `9e10605`)

**In breve.** La causa è trovata e dimostrata, sul caso minimo e sulla gonna vera. **Non è la collisione e non servono i due livelli per la vita:** la fettuccia di D76 funziona se ha il peso del bordo rifinito che rappresenta, più un `min` nella sua passata. Regola 5: con fettuccia lunga carta, 40 g/m e passo stabile le quattro parti valutabili passano alla 44 e alla 54 a 15 sotto-passi (con 20 g/m: 44 a 15, 44 e 54 a 20 e 30); **alla 38 no, e non passa nemmeno a bordo vita inchiodato**; la parte sulla quota ("casa") non è valutabile alla lettera a nessuna taglia. Regola 6: fallisce a 15 e 20, **passa a 30 sotto-passi (+1,56%)**: è R1 puro, un'altra causa. Regola 7: come in T07b. Tutto **misurato** sul solver di riferimento su CPU, salvo dove è scritto "presunto"; nulla sulla GPU. Stessi numeri a ogni lancio.

**Come si rilanciano** (`#[ignore]`, release, `--ignored --nocapture`). `-p mou-sim --test probe_band a_tape_on_hips` (caso minimo, 11 s). `-p mou-core --test sim_probe`: `waist_of_the_wheel_skirt_with_the_tape` (regola 5 con le righe `T07c`, 2 min), `warp_of_the_dress` (6), `sleeve_with_the_tape` (7), `passes_on_the_waist` e `first_frames_of_the_waist` (cosa fa ogni passata al bordo vita), `rim_of_the_waist_vertex_by_vertex` (il bordo vertice per vertice, chi si muove ancora, quali triangoli sono oltre il 20%), `waist_against_the_substeps` (3 min), `girths_round_the_waist`. Test permanenti in `mou-sim/tests/cpu_bands.rs` (14 test, di cui 3 proptest).

### La causa

Un vincolo risolto una volta per sotto-passo con il moltiplicatore che riparte da zero **regge una forza solo come violazione che gli resta**. Per un giro di `n` vertici di massa `m` sotto una tensione `T`: `C* = T·dt²·Σw|∇C|² = 4π²·T·dt² / (n·m)`, dove `n·m` è la massa dei vertici del giro (non dipende dal passo della mesh). È la condizione di Courant della fettuccia come corda: velocità d'onda `√(T·s/m)`, e il passo regge solo se `dt ≤ ½·s·√(m/(T·s))`. Alla 44 la gonna pesa 127 g, i 48 vertici del bordo vita 0,85 g in tutto (0,018 g l'uno); tenerla su fianchi che si allargano di 0,19 chiede circa 1 N. Con questi numeri: onda a 29 m/s, limite 0,26 ms contro 1,11 ms del sotto-passo (**4,3 volte oltre**), `C*` = 60 mm. I tre fatti che lo compongono:

1. **La correzione della fettuccia la disfa la pelle, tutta.** La correzione sta nel piano del giro (per una vita: orizzontale, verso l'interno); `collide`, che viene dopo, riprende la parte dentro la pelle e il suo attrito riprende quella lungo la pelle ogni volta che la pendenza è sotto l'angolo d'attrito (`tan θ` 0,19 contro `μ` 0,4). Alla 44, primo frame, media sui vertici: `bands` −0,795 mm e giro da +9,75 a +2,96 mm sulla carta; `collide` +0,833 mm e giro a +9,84; spostamento netto 0,009 mm. Test permanente `under_the_friction_angle_the_skin_gives_back_all_the_tape_took`: su un cono a 0,19 i vertici tornano dov'erano entro 1 µm con 24 mm di eccesso; a 1,37 (la palla di T07b) le stesse due passate portano il giro su di oltre 1 mm e tolgono più del 40% dell'eccesso. Della fettuccia resta quindi solo la **pressione**, cioè attrito, e la pressione vale quanto il giro è troppo lungo.
2. **Per reggere serve un eccesso che il bordo di tela nuda non può avere.** Caso minimo (`probe_band.rs`: mezza ruota di 550 mm, 130 g, appesa per il bordo a un cono a 0,19, fettuccia lunga esattamente quanto il guscio: nulla è troppo corto per nulla; 15 sotto-passi, 8 s):

| Fettuccia | nessuna | 0 g/m (D76) | 5 | 10 | 20 | 40 |
| --- | --- | --- | --- | --- | --- | --- |
| Giro oltre la fettuccia, `μ` 0,4 | +274,7 mm | +37,4 | +6,4 | +3,7 | +2,1 | +1,2 |
| `C*` della formula, senza attrito / con tutto l'attrito | — | 63,8 / 19,0 | 12,2 / 3,6 | 6,9 / 2,0 | 3,8 / 1,1 | 2,2 / 0,6 |
| Giro oltre la fettuccia, `μ` 0 | — | cade, 19,8 m/s | — | — | +3,7 | +2,1 |

   Senza attrito la misura coincide con la formula (3,7 contro 3,8; 2,1 contro 2,2); con l'attrito sta tra i due estremi. Con i sotto-passi scende come `dt²`: 0 g/m a 30 / 60 / 120 dà +8,9 / +2,9 / +1,0 mm. Sulla gonna vera alla 44 (fettuccia + 2π·2 mm perché nulla sia troppo corto): giro oltre la fettuccia +12,5 / +6,0 / +3,1 / +1,8 mm con 5 / 10 / 20 / 40 g/m; la formula con `T` = 1,04 N (127 g su 0,19, senza attrito) dà 11,4 / 6,3 / 3,3 / 1,7.
3. **Oltre 3 mm di eccesso la risoluzione vibra.** La passata è un passo esplicito del flusso che accorcia la curva: uno zigzag di ampiezza `a` viene moltiplicato per `1 − 4w|Δλ|/s`, quindi appiattito finché `|Δλ| ≤ s/(4w)` e rovesciato oltre; su un giro tondo è un eccesso di `π²·s/n` = 3,1 mm (720 mm a 15 mm). La fettuccia lunga carta è 7–13 mm più corta del guscio a +2 mm a tutte e tre le taglie (sotto), e per reggere ne chiederebbe 60: sempre oltre. Dove la pelle rimette i vertici a posto non si vede; dove il giro è staccato (alla 44 una decina di vertici sul cavo della schiena, da 1 a 8 mm dal guscio) lo zigzag si rovescia a ogni sotto-passo: sono gli 8–24 m/s di T07b.

**Togliere e rimettere, gonna 44, 15 sotto-passi, fettuccia lunga carta:** senza peso ×1,310 e 24 m/s; con 5 g/m ×1,027; 10 g/m ×1,012; 20 g/m ×1,011; 40 g/m ×1,014, tutte ancora non ferme (0,7–2,7 m/s: il punto 3). Con in più il passo stabile: 20 g/m ×1,011 a riposo in 6,90 s, 40 g/m ×1,012 in 6,65 s. Tolto di nuovo il peso e lasciato il passo stabile: ×1,205, ferma (come senza fettuccia). Con i sotto-passi al posto del peso (`waist_against_the_substeps`): la fettuccia di D76 nuda dà ×1,310 / 1,044 / 1,013 / 1,014 a 15 / 30 / 60 / 120, cioè regge da 60 in su, e vibra sempre (6–24 m/s); con il passo stabile a 120 è ferma in 5,73 s a ×1,013.

**La tela da sola non tiene la vita, a qualunque convergenza.** Senza fettuccia il bordo vita alla 44 va a ×1,218 / 1,139 / 1,084 / 1,068 / 1,060 a 15 / 30 / 60 / 120 / 240 sotto-passi (regola 1 da +1,64% a +0,04%): converge verso ×1,06 e 37 mm più in basso, contro il ×1,028 della regola. **Quindi un solver della sola tela, due livelli compresi, non fa passare la regola 5** (presunto per i due livelli, che non esistono: la misura è la convergenza a 240 sotto-passi). E l'eccesso della fettuccia dipende da massa del giro e `dt`, non dalla convergenza della tela.

**Le cinque ipotesi di partenza.** (1) Vincoli incompatibili: vero ma non è la causa prima: con il giro compatibile (+2π·2) ancora ×1,293; conta per il punto 3. (2) Ordine delle passate: è il meccanismo del punto 1, ma mettere la fettuccia dopo la pelle non serve (T07b). (3) Attrito: è ciò che cancella la parte lungo la pelle; senza attrito però cade lo stesso (serve `C*` 64 mm). (4) Energia: sì, è il punto 3, e non viene dal trattamento dei salti. (5) Posa: no. Ma dai giri del tronco (`girths_round_the_waist`): il punto più stretto è 594,6 mm a y 1012 alla 38 (il bordo nasce a 1027,9, 16 mm **sopra**; carta 599,9), 720,6 a y 1031 alla 44 (nasce a 1026,5; carta 720,5), 936,7 a y 1041 alla 54 (nasce a 1025,0, 16 mm **sotto**; carta 941,7). Il guscio a +2 mm è ovunque 7–13 mm più lungo della carta: **la "casa" della regola 5 non esiste a nessuna delle tre taglie.**

### Cosa non ha retto (misurato, resta nel codice come diagnosi)

**Dopo T13a (D85) questi rami non sono più nel codice.** `Tuning::band_on_skin`, `band_grip_mm`, `band_taut_mm`, `band_step`, `bands_last`, la funzione `grip`, le costanti `BAND_ON_SKIN_MM` e `BAND_TAUT_MM`, i loro test in `cpu_bands.rs` e le righe delle sonde che li usavano si ritrovano al commit `9e10605` (`git show 9e10605:crates/mou-sim/src/cpu.rs`); i numeri qui sotto e quelli di "Da T07b" sono stati misurati lì e non si possono più rilanciare da `main`. Lo stesso vale per ogni riga "fettuccia di D76" senza passo stabile.

- **Fettuccia risolta sulla pelle** (`Tuning::band_on_skin`: del gradiente si toglie la parte dentro la pelle, passo di Newton lungo ciò che resta): ×1,380, e ×1,351 con +2π·2. Tutto l'eccesso va tolto scivolando, 1 mm di lunghezza per 5 di scivolamento alle pendenze di una vita, e dove la pelle non pende non c'è nulla per cui dividere.
- **Presa** (`band_grip_mm`: gli scivolamenti del sotto-passo che lascerebbero il giro più lungo della fettuccia vengono ritirati; `band_taut_mm`: a fettuccia tesa nessuno scivolamento): bordo a ×1,104 / 1,025 / 1,019 (38 / 44 / 54) e ×1,035 / 1,026 / 1,017, ma mai ferma (0,2–7 m/s) e 27–54 triangoli oltre il 20%. Il perché si legge passata per passata: lo stiramento sposta il vertice del bordo di 1,66 mm a sotto-passo e la presa lo rimette dopo, così i fili che pendono da lui restano lunghi di quanto è stato spostato (anello peggiore fino a +14% contro +3,7…+4,8% a bordo inchiodato). Con la presa estesa a 30 mm il bordo non scende ma si stacca dalla pelle (meno di metà dei vertici sul guscio) e arriva a ×1,069. Un vertice tenuto deve essere **pesante mentre si risolvono i fili**, non rimesso a posto dopo: è ciò che fa il peso.
- **Fettuccia pesata e lunga quanto il guscio (+2π·2)**: regge (×1,015–1,031 con 10–40 g/m) ma scivola finché non è tesa, a sella: davanti e dietro 20–35 mm più in basso dei fianchi (davanti il corpo rientra sotto la vita: scendere lì accorcia il giro), media 17–44 mm sotto la partenza. Non proposta.

### Proposta: la fettuccia ha il peso di una cintura, e il suo passo resta stabile

- **Peso (dati, zero passate):** ai vertici di un giro con fettuccia si aggiunge la massa del bordo rifinito. Il solver tiene aree inverse (`pos.w`), quindi è un'area: `1 / (area + larghezza × tratto)`, `tratto` = lunghezza del giro / punti, metà a ciascuno dei due vertici di un salto. 20 g/m con Tela sono 133 mm di tela per mm di bordo (una cintura di 30 mm in quattro strati più interno), 40 g/m 267 mm. Espresso in larghezza di tela non tocca le uniformi e cresce con il peso del tessuto (presunto che basti per tessuti pesanti: non misurato). **È un'assunzione in più oltre alla fettuccia, da scrivere nella guida:** il bordo vita ha una cintura.
- **Passo stabile (`Tuning::band_stable`, un `min` per vertice e un `max` sul moltiplicatore):** `|Δλ| ≤ min_k s_k/(4·w_k)`, `s_k` il più corto dei due lati del vertice. Una fettuccia che non può reggere dentro il limite scivola invece di vibrare. Nessun buffer, nessuna uniforme, nessuna lettura della pelle: la passata resta a 5 buffer. A opzioni spente il solver dà gli stessi byte di `25ff904` (confronto una tantum con il vecchio `cpu.rs`: 32 corse di 200 passi con fettucce tese, lente e assenti, due schemi, compressione 1 e 0,001, 15 e 20 sotto-passi).
- **Lunghezza:** quella di D76, la carta. Il bordo misura +8…+10 mm sulla carta (è il guscio), dentro il +13 mm + 1% della regola.
- **Quanto peso:** dalla condizione di Courant `m ≥ 4·T·dt²/s` per vertice: per 1 N a 15 mm servono 23 g/m a 15 sotto-passi, 13 a 20, 6 a 30. Combacia con le misure: 20 g/m è al limite a 15 (44 sì, 54 no) e largo a 20.

**Regola 5** (gonna-ruota, D82 salvo dove detto; bordo ≤ carta + 13 mm + 1%; quota: dalla partenza / dal punto più stretto della pelle, che è la lettura della "casa" scritta nella sonda prima di misurare, soglia 15 mm):

| Configurazione | Taglia | Bordo vita | Quota, mm | Regola 1 | Oltre il 20% | A riposo |
| --- | --- | --- | --- | --- | --- | --- |
| 20 g/m, stabile, 15 sotto-passi | 38 | 606,4 (+6,5) sì | −11,3 / +4,6 | +1,61% | 6 **no** | **no**, 72 mm/s |
| | 44 | 728,7 (+8,1) sì | −6,8 / −11,3 | +1,47% | 0 | 6,90 s |
| | 54 | 950,1 (+8,4) sì | −7,5 / −23,5 | +1,31% | 0 | **no**, 83 mm/s |
| 40 g/m, stabile, 15 | 38 | 610,0 (+10,1) sì | −1,8 / +14,1 | +1,60% | 4 **no** | **no**, 95 mm/s |
| | 44 | 729,1 (+8,5) sì | −2,0 / −6,5 | +1,50% | 0 | 6,65 s |
| | 54 | 949,9 (+8,2) sì | −2,0 / −18,0 | +1,37% | 0 | 7,77 s |
| 20 g/m, stabile, 20 | 38 | 609,6 (+9,7) sì | −2,7 / +13,2 | +0,92% | 0 | **no**, 78 mm/s |
| | 44 / 54 | 729,1 / 950,0 sì | −2,4 / −2,3 dalla partenza | +0,85 / +0,75% | 0 / 0 | 7,63 / 7,63 s |
| 20 g/m, stabile, 30 | 38 | 610,4 (+10,5) sì | −1,0 / +15,0 | +0,37% | 0 | **no**, 34 mm/s |
| | 44 / 54 | 730,2 / 949,8 sì | −0,4 / −0,6 dalla partenza | +0,40 / +0,24% | 0 / 0 | 6,70 s / sì (5,8 mm/s) |
| Controllo: bordo vita inchiodato, 15 | 38 | 611,0 (+11,1) sì | 0 / +15,9 | +1,59% | 2 **no** | **no**, 33 mm/s |
| | 44 / 54 | 730,9 / 952,1 sì | 0 / 0 dalla partenza | +1,51 / +1,38% | 0 / 0 | 6,82 / 6,23 s |

Lette contro il punto più stretto, la 54 fallisce sempre (−16…−24 mm) e fallisce anche il bordo inchiodato (−16,0; alla 38 +15,9): quella lettura misura dove è stata tracciata la linea di vita, non il solver. Contro la partenza la proposta sta entro 15 mm ovunque. **La parte sulla quota va riscritta da chi ha scritto la regola**; io non la do né per passata né per fallita.

**Regola 6 — abito 44: fallisce a 15 e 20, passa a 30. È R1, non la vita.** Ordito del corpetto con 20 g/m e passo stabile: +6,05% a 15 (57,6 mm/s, 96 oltre il 20%), +3,67% a 20 (D82), **+1,56% a 30** (a riposo in 7,03 s, 0 oltre il 20%), +0,88% a 40: scende come `dt²` (6,05 × ¼ = 1,51). Diagnosi: con una fettuccia pesata anche sulla cucitura di vita (un giro di 52 vertici, 751,5 mm: l'abito ha 31 mm di agio in vita, quindi la gonna pende dal corpetto finché non scende di circa 30 mm) +4,43% a 15 e +3,51% a 20: aiuta poco. Il corpetto porta la gonna (129 g) dalle spalle, come in un abito vero; è lo stiramento sotto carico di un solver a una passata.

**Regola 7 — corpetto-manica 44: come in T07b.** A 15: coppia 1,72 mm (no), fili 0, riposo 4,68 s, fondo ×1,002. A 20 con le cuciture due volte: 0,40 mm, passa (riposo 4,30 s). A 30: 0,40 mm, passa senza le cuciture due volte (riposo 3,67 s). I cordoni non hanno peso; il passo stabile non li cambia.

### Opzioni per l'architetto (passate: 17 per sotto-passo con la fettuccia, D77)

| | A — un livello, fettuccia pesata e passo stabile | B — due livelli (R1) più la stessa fettuccia |
| --- | --- | --- |
| Regola 5 | 15: 44 (54 solo con 40 g/m); 20 e 30: 44 e 54; 38 solo il riposo manca | come A: i due livelli non toccano la vita |
| Regola 6 | 15 e 20 no; **30 sì (+1,56%)** | presunto sì a 15: è lo stiramento sotto carico per cui R1 esiste. Non misurato |
| Regola 7 | 20 con cuciture due volte (19 per sotto-passo), o 30 | non misurato |
| Passate per frame | 255 a 15, 340–380 a 20, **510 a 30** | 255 più i livelli (da progettare) |
| Stato | misurato su CPU | il solver non esiste |

**Raccomando A, e di far ripartire T13 subito:** le passate sono le stesse a 15, 20 e 30 sotto-passi (il numero è un'uniforme), la fettuccia è quella di T07b più un `min`, e nessuna delle tre regole chiede oggi i due livelli per la vita. La scelta tra 30 sotto-passi e i due livelli resta aperta solo per la regola 6 e la decide il budget misurato sulla GPU (T28): 510 passate sono quelle che D77 dava per 10 mm. Peso: 20 g/m se si va a 20 o 30 sotto-passi, 40 g/m se si resta a 15.

**Per T06b.** Il peso va in `pos.w` dei vertici dei giri di bordo libero al momento dell'impacchettamento (nella sonda lo fa `weigh` in `tests/common/sim_probe.rs`, in g/m con la densità di Tela); i giri dei cordoni restano senza. La sonda ha anche i giri delle cuciture di vita (`Worn::seam_loops`), solo come diagnosi.

**Per T13.** `cpu::bands_tuned` prende ora il collisore, ma lo leggono solo le due diagnosi: la via proposta non campiona la pelle. Nella prima camminata, per vertice: `stable = min(stable, min(lato prima, lato dopo) / (4·w))` con il `w` già fuso dei due vertici di un salto; poi `lambda = max(lambda, −stable)`.

### Ciò che resta non spiegato o non misurato

- **La 38 non passa nemmeno a bordo inchiodato.** A 15 sotto-passi 2–6 triangoli a ×1,20–1,26 lungo l'ordito a 38–57 mm dal bordo (2 con il bordo inchiodato); a 20 e 30 non ci sono più, quindi presunto R1. Non guardato oltre.
- **Vibrazione sulla cucitura del centro dietro.** Ciò che tiene sveglia la 38 (33–95 mm/s, anche a bordo inchiodato) e la 54 con 20 g/m a 15 (83 mm/s) sono 4–8 vertici, a coppie cucite, su x = 0 tra y 800 e 870, appoggiati al guscio: il solco dei glutei. Presunto: una coppia cucita in una piega concava della pelle, con la distanza che cambia lato. Non dipende dalla vita; va guardata con T14 (SDF) perché decide il riposo.
- **Quanta parte della tensione regge l'attrito:** le misure sulla gonna vera combaciano con il valore senza attrito (1,04 N); non separato.
- L'abito a 15 non è a riposo (57,6 mm/s) anche con la fettuccia ferma: non guardato.
- **Non misurato:** GPU e Chrome; il passo a 10 mm; il peso sugli altri giri (orlo, giromanica: lo scollo dell'abito sì, senza effetti); tessuti diversi da Tela; le taglie 38 e 54 per le regole 6 e 7; i due livelli.

## Da T13a — l'oracolo come deciso (2026-11-26; `8f9ccc6`)

**In breve.** `cpu.rs` è la specifica di D83, D85, D86: `bands` taglia sempre il moltiplicatore, le diagnosi fallite sono uscite, la massa del bordo è una funzione pubblica di `mou-sim`. Senza giri il solver dà gli stessi byte di `2c6e2fb`. Regole 5–7 rilanciate: **stesso esito di T07c ovunque**; unica cosa da guardare, il tempo di riposo della manica (sotto). Tutto **misurato** sul solver di riferimento su CPU con pelle BVH e giri fatti a mano; nulla sulla GPU, nulla sull'SDF.

**Firme finali** (`crates/mou-sim/src/cpu.rs`):
- `Band { first: u32, count: u32, rest0: f32, rest1: f32 }`, 16 byte, `Pod`: invariata. Il peso non sta qui ma in `pos.w`.
- `pub fn bands(state: &mut State, cloth: &Cloth<'_>, u: &Uniforms)`: dopo `links`, prima di `collide`. Un'invocazione per giro, due camminate, 5 buffer (`pos`, `disp`, `delta`, `bands`, `band_vertices`), f32, zero allocazioni, nessuna lettura della pelle. **"Nessuna uniforme" va letto così:** nessuna sua; dal blocco che c'è legge `ramp` e `alpha_link`, come in T07b. Prima camminata, per vertice: `delta[v] = (gradiente, w)`, `length += lato` (non sui salti), `denominator += w·|g|²` (una volta per salto), `stable = min(stable, min(lato prima, lato dopo) / max(4·w, 1e-20))` con il `w` già fuso dei due vertici di un salto. Poi `lambda = max(−C / max(denominator, 1e-20), −stable)` e la seconda camminata applica `delta.xyz · (delta.w · lambda)`. `bands_tuned` non esiste più.
- `Tuning { shear_last: bool, bend_passes: u32, link_passes: u32 }`, `Tuning::OFF = { false, 1, 1 }`: solo variazioni che ripetono o riordinano passate esistenti. `substep_tuned` ha la firma di prima.
- `pub const BAND_CLOTH_MM: f32 = 133.0` (mm di tela per mm di bordo: con Tela 19,95 g/m, non 20,00; T07c misurava 133,33).
- `pub fn band_areas(ring: &[u32], length_mm: f32, cloth_mm: f32, add: impl FnMut(usize, f32))`: chiama `add(vertice, mm²)` una volta per voce del giro, in ordine. Quota per punto `cloth_mm · length_mm / (voci − salti)`, metà a ciascuno dei due vertici di un salto; la somma è `cloth_mm · length_mm`. `length_mm` è `Band::rest0` (la carta). Zero allocazioni; giro vuoto o di soli salti: nulla.
- `pub fn inv_area_with(inv_area: f32, added_mm2: f32) -> f32`: `1 / (1/inv_area + added)`; un vertice inchiodato (0) resta 0.

**Test permanenti** (`mou-sim/tests/cpu_bands.rs`, 17, di cui 5 proptest): `without_loops_the_solver_is_the_one_of_before` (impronte FNV di 4 corse registrate a `2c6e2fb` con lo stesso test, debug e release: 2 schemi × 15 e 20 sotto-passi, link, palla, compressione 1), `without_loops_a_substep_is_the_six_other_passes` (`substep` = `substep_tuned(OFF)` = le sei passate a mano, `disp` e `delta` compresi), `a_slack_tape_changes_no_byte` (c'era). Nuovi sul limite: su un poligono regolare oltre il limite il raggio passa da `r` a `r·(1 − sin²(π/n))` qualunque sia l'eccesso e la massa; nessun vertice si sposta più di metà del suo lato più corto (proptest con salti e masse diverse); sotto il limite un passo toglie l'eccesso (proptest); zigzag appiattito e mai rovesciato in 20 passi; casi degeneri (lato nullo: limite zero, nulla si muove al bit; tutti i vertici coincidenti; tutti inchiodati; giro schiacciato su una retta). **Tre test di prima chiedevano l'eccesso tolto in un passo solo con eccessi del 5–37%: ora usano eccessi sotto il limite (2 mm).** La quantità di moto si legge su `disp`, non sulla differenza di posizioni (con correzioni di centesimi di mm l'arrotondamento a 100 mm dall'origine vale 5·10⁻⁴).

**Regole 5–7** (D82 con la quota di D84; 15 mm, diagonali uguali, `ROUNDS_NONE`, compressione ×0,001, Tela, 8 s, BVH; fettuccia con `BAND_CLOTH_MM` sui giri alti, senza peso sui cordoni). Si rilanciano come in "Da T07c": `waist_of_the_wheel_skirt_with_the_tape` (66 s), `warp_of_the_dress` (34 s), `sleeve_with_the_tape` (17 s).

| Regola | Capo | 30 sotto-passi | 20, cuciture due volte | T07c (20 g/m, stabile) |
| --- | --- | --- | --- | --- |
| 5 | ruota 38 | **non passa**: non a riposo, 34,0 mm/s. Bordo 610,3 (+10,5) sì; quota −1,0 (vertici −2,8…−0,3); +0,36%; 0 oltre il 20% | **non passa**: 78,0 mm/s. 609,6; −2,7 (−6,6…−0,1); +0,92%; 0 | uguale: 34 e 78 mm/s (atteso, D88) |
| 5 | ruota 44 | **passa**: 730,2 (+9,7); −0,3 (−1,0…+0,1); +0,40%; 0; riposo 7,05 s | **passa**: 729,1; −2,4 (−5,5…−0,1); +0,87%; 0; 7,57 s | uguale (6,70 e 7,63 s) |
| 5 | ruota 54 | **passa**: 949,7 (+8,1); −0,6 (−4,4…+2,1); +0,24%; 0; 8,2 mm/s alla fine | **passa**: 949,9; −2,3 (−8,7…+1,0); +0,76%; 0; 7,13 s | uguale (5,8 mm/s; 7,63 s) |
| 6 | abito 44 | **passa**: ordito peggiore +1,57%; 0 oltre il 20%; riposo 7,08 s | **non passa**: +3,56%, 25 oltre il 20%; riposo 7,38 s | 30: +1,56%, 7,03 s. 20 una volta: +3,67% (ora +3,55%) |
| 7 | corpetto-manica 44 | **passa**: coppia 0,33 mm; fili 0; fondo ×1,000; **riposo 4,75 s** | **passa**: 0,28 mm; fili 0; ×1,001; riposo 4,00 s | 30: 0,40 mm, **3,67 s**. 20 due volte: 0,40 mm, 4,30 s |

- Regola 5 alla 54 a 30: "a riposo" è la lettura della sonda (velocità massima alla fine sotto 10 mm/s), come in T07c; i 30 frame fermi di fila non arrivano entro 8 s.
- Regola 6 a 20 con le cuciture due volte fallisce come con una: è ciò che D86 mette in conto (allora si chiede all'utente).
- **Riposo della manica a 30: 4,75 s contro 3,67 di T07c, soglia 5.** Non è il solver: con 20 g/m esatti dà 4,30 s e con 25 g/m 3,82 s (righe provvisorie, non rimaste). Il momento in cui scattano i 30 frame fermi si sposta di un secondo per differenze di peso di tre millesimi: il margine sulla regola 7 a 30 è più sottile di quanto la riga di T07c lasciasse credere. A 30 con le cuciture due volte: 4,13 s, 0,25 mm.
- A 15 (fuori per D86), come T07c: ruota 38 no (6 oltre il 20%, 71,5 mm/s), 44 sì, 54 no (17,0 mm/s; T07c 83); abito +6,05%; manica coppia 1,70 mm.
- Controlli a 30 sotto-passi, ruota: bordo inchiodato 38 / 44 / 54 = 43,2 / 13,6 / 4,7 mm/s (la 44 inchiodata **non** è a riposo a 8 s; a 15 lo era in 6,82 s); fettuccia senza peso ×1,103 / 1,107 / 1,110 e −66 / −67 / −106 mm; senza fettuccia ×1,119 / 1,139 / 1,118. Abito senza fettuccia allo scollo: +1,68% e 70 mm/s, non a riposo. Manica senza fettuccia: coppia 1,41 mm.

**Caso minimo** (`probe_band a_tape_on_hips`, 13 s), ora sempre con il passo stabile: 20 g/m a 15 / 20 / 30 / 60 sotto-passi lascia il giro a +2,1 / +1,3 / +0,7 / +0,3 mm (limite 3,1). Sotto il peso giusto la fettuccia non vibra ma scivola: 10 g/m a 15 dà +14,9 mm (con il passo intero +3,7 e vibrava), 0 g/m +253. Senza attrito 20 g/m a 15 scivola (+75,6: `C*` 3,8 contro 3,1), 40 g/m regge (+2,1).

**Per T06b.**
- Peso: per ogni giro alto `band_areas(ring, band.rest0, BAND_CLOTH_MM, |v, mm2| positions[v][3] = inv_area_with(positions[v][3], mm2))`, una volta, dopo le aree nodali. È esattamente ciò che fa `weigh` in `mou-core/tests/common/sim_probe.rs` (stessa funzione): il confronto "entro 1e-6" di §14 diventa un confronto al bit. Giri dei cordoni: non chiamarla.
- `ring` è la fetta di `band_vertices` con i suoi `BAND_JUMP`; `length_mm` la carta **senza** nulla aggiunto.
- La sonda tiene il bordo fermo (`hold_top_s`) ricordando il `w` pesato: se T06b inchioda e rilascia, il peso va rimesso da lì e non da `Garment::positions`.
- Un lato di lunghezza nulla in un giro ferma la fettuccia di quel giro finché la tela non lo riapre (limite zero): un giro non deve avere due vertici consecutivi coincidenti che non siano un salto.

**Per T13.**
- La passata è quella sopra; rispetto a T07b in più solo `stable` (un `min` per vertice nella prima camminata) e il `max` sul moltiplicatore. Il caso `C ≤ 0` esce dopo la prima camminata con `delta` già scritto.
- Ordine delle operazioni da ricalcare per avere gli stessi bit: `len_in.min(len) / (4.0 * w).max(1e-20)`; `(−C / denominator.max(1e-20)).max(−stable)`; correzione `delta.xyz * (delta.w * lambda)`.
- `DRAPE_SUBSTEPS` e `DRAPE_LINK_PASSES` sono dell'encoder (D86): nell'oracolo sono `Settings::substeps` e `Tuning::link_passes`.
- L'oracolo non ha benchmark criterion: vive nei test (D74), il budget è della passata GPU.

**Non misurato:** GPU e Chrome; l'SDF (T14b); i giri veri di T06b; 38 e 54 per le regole 6 e 7; tessuti diversi da Tela; 10 mm. `waist_against_the_substeps`, `passes_on_the_waist`, `first_frames_of_the_waist`, `rim_of_the_waist_vertex_by_vertex` e il sintetico `a_skirt_without_a_waistband…` di T07b compilano con le righe nuove ma **non sono stati rilanciati**. La vibrazione della 38 non è stata guardata (D88).

**Rosso non mio, visto alla consegna:** `cargo clippy --workspace -- -D warnings` fallisce su `mou-sim/src/sdf.rs` (3 lint); `mou-sim/tests/{mesh,mesh_no_alloc,pack}.rs` e `mou-core/tests/{sim_mesh_golden,sim_pack_golden}.rs` falliscono con `STEP_MM = 15` in `mesh.rs`, lavoro in corso di altri autori. Sui miei file clippy è pulito.

## Da T12a

Costanti del capo allineate a D77, D78, D86, D87: `STEP_MM` 15 mm, `Diagonals::Same`,
`ColorOrder::Ascending`, `ROUNDS_NONE`, `DRAPE_SUBSTEPS = 30`, `DRAPE_LINK_PASSES = 1`
(non ancora lette).

| abito | vertici | triangoli | colori (Same, nessun giro) |
|---|---|---|---|
| 38 | 4 990 | 9 180 | 10 |
| 44 | 5 401 (11 894 a 10 mm) | 9 958 | 10 |
| 54 | 6 298 | 11 690 | 10 |

Costruzione `scene/drape_build_abito`: 4,04 ms mediana (9,53 ms in baseline a 10 mm), 11
fette, la peggiore 0,96 ms; macchina carica, baseline non registrata.

Soglie del bordo (`sim_mesh_golden`): `OFF_MM` e `AREA_OFF` ora valgono il limite a 10 mm
× (`STEP_MM`/10)², cioè 3,375 mm e 2,25e-3: lo scarto è una freccia di corda. Scarto massimo
misurato a 15 mm, mm (38 / 44 / 54): gonna 0,46 / 0,34 / 0,42; corpetto 1,62 / 1,31 / 1,18;
gonna-piega 0,46 / 0,34 / 0,42; corpetto-piega 1,73 / 1,35 / 1,18; gonna-ruota 0,83 / 0,41 /
0,38; corpetto-manica 1,23 / 1,59 / 1,12; abito 1,08 / 1,48 / 1,54. Area al più 1,5e-3. Il
peggiore (`corpetto-piega` 38, davanti, tratto 10 di 13, 147,5 mm, 10 corde da 14,75 mm) è
una curva stretta del giromanica, non uno spigolo: il contorno gira di 16° tra due punti a
3,9 mm (raggio circa 14 mm), a metà del tratto; gli altri sopra 1,2 mm sono anch'essi curve
(svolta 2–16°) a metà di tratti lunghi.

Colori (`sim_pack_golden`): il test prova solo `Diagonals::Same` con `ROUNDS_NONE`, limite 12:
al più 10 (9 dopo due giri). `Alternate`, tolto dal test, dava 13 su `gonna-ruota` 54 e 11
dopo due giri.

## Da T06b — giri di bordo libero, classi e peso (2026-11-26; `07609f8`, `a13e7da`, `3334e70`, `75594d0`, `641c6b2`, `92f9634`, `a7d95bd`, `29ce25e`, `485e3b4`, `fba802b`)

**Chiuso con D89 (coda di T06b; `eeccfdf`, `3062c2b`):** l'elenco delle attese era sbagliato, non la regola. `gonna` e `corpetto` sono mezzi capi fuori dalla M4 (R11): un giro per metà, `Bare`, nessuna fettuccia; la riga in `drape.rs` è entrata. Ciò che segue è come è stato trovato, con le righe aggiornate dove dicono "non è entrata".

**Guardia di D83: scattava su un capo, T06b si era fermato prima di collegare i giri alla scena.** Tutto **misurato** sulla posa di T04 con la mesh a 15 mm e diagonali uguali; nulla sulla GPU.
- **Sui 5 golden a specchio × 38 / 44 / 54 passa:** ogni giro è nella classe scritta prima di misurare e nessun coseno è entro 0,1 dalla soglia 0,5. Il più vicino è lo scollo di `corpetto-manica` alla 54, +0,736 (margine 0,236); tra i non alti la giromanica dell'abito alla 54, +0,049.
- **Su `gonna` (la terza gonna, quella senza centro) no:** i suoi due pezzi sono tagliati due volte ma nessun bordo è dichiarato centro (né piega, né cucito, né aperto), quindi il capo sono due metà staccate e il bordo libero di ogni metà è **un giro solo**: vita, centro davanti, orlo, centro dietro. Coseno −0,152 / −0,161 / −0,164: `Bare`, nessuna fettuccia e nessun peso. La vita di `gonna` non è un giro suo e non è alta, mentre D83 scrive "vita delle tre gonne = alti". `corpetto` è fatto allo stesso modo (un giro per metà con scollo, centri e fondo: −0,131 / −0,175 / −0,244, più le due giromaniche −0,080 / −0,001 / +0,054), ma D83 non mette il suo scollo tra gli alti. Nessun coseno vicino alla soglia.
- Soglia non toccata, nessuna eccezione, nessuna regola in più (spezzare un giro agli angoli, o classificare per tratto, sarebbe una regola nuova: è dell'architetto). **Presunto, non misurato:** una mezza gonna aperta davanti e dietro cade comunque, con o senza fettuccia.

**Firme** (`crates/mou-sim/src/sew.rs`):
- `pub fn loops<M: Borrow<SimMesh>>(pieces: &[SewPiece<'_>], meshes: &[M], sewing: &Sewing, out: &mut Loops)`: dopo `sew`, con gli stessi `pieces` e `meshes` e il `Sewing` che `sew` ha scritto (legge quali tratti sono cuciti dai suoi buffer di lavoro). Non serve la posa. Mai panico, stessi byte, zero allocazioni a buffer cresciuti.
- `Loops { bands: Vec<Band>, vertices: Vec<u32>, edge_mm: Vec<f64>, inside: Vec<u32>, class: Vec<LoopClass>, cosine: Vec<f64>, open_chains: u32, open_edges: u32, .. }` con `ring(k)`, `jumps(k)`, `closed_edges()`, `taped()`, `classify(&mut self, positions: &[[f32; 3]])`. **Tutti** i giri chiusi, anche quelli senza fettuccia: `bands[k]` ha `first` / `count` dentro `vertices`, `rest0` = carta, `rest1` = carta (cordone: ogni segmento arricciato diviso il suo rapporto). `edge_mm` e `inside` sono per voce di `vertices`: la lunghezza di carta del segmento che parte da lì e il terzo vertice del suo triangolo (`NO_VERTEX` e 0 su un salto).
- `LoopClass::{Bare, High, Cord}` con `taped()`; `HIGH_COSINE = 0.5`, `DIRECTION_FLOOR_MM = 1e-6`, `NO_VERTEX`.
- `Loops::classify(posizioni)`: le posizioni del capo come le dà `Placed::positions` (pezzo, poi copia), Y in alto. Per segmento `a → b` con terzo vertice `c`: direzione bordo→tela = la parte di `c − a` ortogonale a `b − a`, normalizzata; coseno con la gravità = `−y`; media pesata su `edge_mm`. Non cordone e coseno ≥ 0,5: `High`; altrimenti `Bare`; un `Cord` resta `Cord` (il coseno si scrive lo stesso). Richiamabile con un'altra posa.
- `crates/mou-sim/src/pack.rs`: `pub fn pack_taped(input: &PackInput<'_>, loops: &Loops, ws: &mut PackWorkspace, out: &mut Garment) -> Result<(), PackError>`. `pack` è invariato (nessuna fettuccia, stessi byte di prima): **scostamento dal task, che diceva "in `pack.rs`" senza firma: i giri non sono un campo di `PackInput`**, perché 20 letterali di `PackInput` stanno in file che altri stavano modificando. Errori nuovi: `PackError::Length("loops")`, `Index("loops")`.

**Come cammina.** Segmenti liberi = segmenti di mesh sui tratti che non sono in nessuna cucitura della tabella e non sono sul centro, su ogni metà e ogni copia. Un vertice con due segmenti liberi è dentro una catena (i vertici sulla piega sono così: nessun salto); con uno è un capo di catena. I vertici cuciti tra loro, anche indirettamente, sono un punto (union-find sulle coppie): se nel punto ci sono esattamente due capi di catena, si salta dall'uno all'altro con `BAND_JUMP` sul primo, anche quando nessuna coppia li unisce direttamente (angolo di tre pezzi: provato a mano). Bocche di pince chiuse e a V, centro `Seam` e centro `Open` con la copia: un salto. Mai due salti di fila, mai un vertice in due giri (`Cloth::check` passa su tutti i capi provati).

**Catene aperte** (`open_chains`, `open_edges`: contate, senza fettuccia): un punto con un capo solo (mezzo capo a specchio spento, centro `Seam` o `Open` senza copia né piega; un lato la cui cucitura non ha l'altro lato) o con più di due (tre bordi in un punto: un lato cucito due volte); un segmento cucito con se stesso (meno di 3 voci). Nei 5 golden × 3 taglie: **nessuna**. **Lettura da confermare:** il task elencava i "bordi `Open`" tra le catene; qui un centro `Open` con la sua copia è chiuso dalle coppie `OPEN` (D63, e "Da T07b") ed è un salto: catena solo a specchio spento.

**Formato dei due buffer** (`Garment::bands`, `Garment::band_vertices`; `GarmentBytes::{bands, band_vertices}`, in fondo a `all()`, che ora ha 14 voci; `Slot::Bands` = 12, `Slot::BandVertices` = 13, `SLOTS` = 14, etichette `mou.cloth.bands`, `mou.cloth.band_vertices`, `STORAGE_USAGES`):
- `bands`: `cpu::Band`, 16 byte: `first: u32`, `count: u32`, `rest0: f32`, `rest1: f32`. Solo i giri `High` e `Cord`, nell'ordine di `Loops`, con `first` ricalcolato: i giri sono contigui in `band_vertices`. `High`: `rest0 = rest1` = carta. `Cord`: `rest0` = carta, `rest1` = carta / rapporto.
- `band_vertices`: `u32`, indice di vertice del capo; bit 31 (`BAND_JUMP`) sul vertice da cui il passo al successivo è una cucitura; l'ultimo del giro torna al primo.
- Peso: solo sui `High`, già dentro `pos.w` (`band_areas(ring, rest0, BAND_CLOTH_MM, …)` + `inv_area_with`); nessun buffer di massa. Senza fettucce i due array sono vuoti e gli altri 12 uguali al byte a prima.
- Passata `bands` in `PASSES` tra `links` e `collide`: legge `pos`, `disp`, `delta`, `bands`, `band_vertices`, scrive `pos`, `disp`, `delta` (5; il massimo resta 6).

**Classi sui golden** (coseno e carta a 38 / 44 / 54; "cuciture" = salti del giro):

| Capo | Giro | Classe | Coseno | Carta mm | Cuciture |
| --- | --- | --- | --- | --- | --- |
| gonna-piega | vita | alto | +0,993 / +0,981 / +0,972 | 600,4 / 720,7 / 941,5 | 5 |
| gonna-piega | orlo | nessuna | −0,990 / −0,985 / −0,967 | 1260,3 / 1496,0 / 1810,9 | 3 |
| gonna-ruota | vita | alto | +0,976 / +0,971 / +0,956 | 599,9 / 720,5 / 941,7 | 3 |
| gonna-ruota | orlo | nessuna | −0,981 / −0,984 / −0,978 | 2301,4 / 2415,1 / 2634,2 | 3 |
| corpetto-piega | scollo | alto | +0,806 / +0,801 / +0,753 | 359,1 / 375,7 / 383,5 | 3 |
| corpetto-piega | fondo | nessuna | −0,989 / −0,992 / −0,990 | 600,4 / 720,7 / 941,3 | 7 |
| corpetto-piega | giromanica × 2 | nessuna | −0,083 / −0,003 / +0,043 | 312,0 / 378,6 / 429,0 | 2 |
| corpetto-manica | scollo | alto | +0,807 / +0,773 / +0,736 | 410,7 / 425,2 / 430,2 | 3 |
| corpetto-manica | fondo | nessuna | −0,988 / −0,992 / −0,989 | 662,6 / 782,8 / 1002,5 | 7 |
| corpetto-manica | fondo manica × 2 | cordone | −0,767 / −0,762 / −0,763 | 460,0 → 287,5 / 516,0 → 322,5 / 567,5 → 354,7 | 1 |
| abito | scollo | alto | +0,819 / +0,789 / +0,746 | 384,7 / 400,1 / 406,2 | 3 |
| abito | giromanica × 2 | nessuna | −0,058 / +0,013 / +0,049 | 337,6 / 403,6 / 450,1 | 2 |
| abito | orlo | nessuna | −0,984 / −0,985 / −0,974 | 2328,4 / 2444,0 / 2663,6 | 3 |

Capi senza centro (`the_garments_without_a_centre_have_no_tape`: dopo D89 afferma 2 giri per `gonna` e 4 per `corpetto`, tutti `Bare`, ognuno da un lato solo del corpo, nessun coseno in 0,4–0,6, nessuna fettuccia impacchettata e gli stessi byte del capo impacchettato senza giri):

| Capo | Giro | Classe | Coseno 38 / 44 / 54 | Carta mm | Cuciture |
| --- | --- | --- | --- | --- | --- |
| gonna | metà (vita + centri + orlo) × 2 | nessuna | −0,152 / −0,161 / −0,164 | 2177,5 / 2341,6 / 2610,2 | 3 |
| corpetto | metà (scollo + centri + fondo) × 2 | nessuna | −0,131 / −0,175 / −0,244 | 1137,6 / 1220,7 / 1361,1 | 4 |
| corpetto | giromanica × 2 | nessuna | −0,080 / −0,001 / +0,054 | 312,1 / 378,6 / 429,0 | 2 |

- I giri sono nominati da dove stanno nella posa (centro del giro a più di 60 mm dal piano di mezzo: giromanica o fondo manica; tra quelli attorno al mezzo il più alto e il più basso), mai dal coseno: `crates/mou-core/tests/sim_loops_golden.rs`, che è la guardia come test permanente (fallisce se una classe cambia o un coseno entra in 0,4–0,6). Si rilancia con `cargo test -p mou-core --release --test sim_loops_golden -- --nocapture` (0,5 s).
- La vita della ruota è il giro che la sonda faceva a mano: 40 / 48 / 62 vertici, 3 salti, 599,9 / 720,5 / 941,7 mm.
- Lo scollo scende con la taglia (0,82 → 0,74). **Presunto:** uno scollo largo e basso (a barca) su una taglia grande può avvicinarsi a 0,6; nessun golden lo misura.
- Il passo più corto di un giro con fettuccia nella posa: 13,9 mm sugli alti, 9,4 mm sul fondo manica (nasce arricciato); nessun lato nullo.

**Regola 5 con i giri veri** (D84; `gonna-ruota`, 15 mm, diagonali uguali, `ROUNDS_NONE`, compressione ×0,001, Tela, 8 s, BVH; `waist_of_the_wheel_skirt_with_the_tape`, 81 s). `Worn::loops` della sonda ora sono i giri di `sew::loops` con fettuccia, e le corse con il peso deciso partono dai byte di `pack_taped` (controllato a ogni corsa: stesse `bands`, stessi `band_vertices`, stesso `pos` al bit).

| Taglia | 30 sotto-passi | 20, cuciture due volte |
| --- | --- | --- |
| 38 | **non passa**: non a riposo, 34,0 mm/s. Bordo 610,4 (+10,5) sì; quota −1,0 (vertici −2,6…−0,1); +0,37%; 0 oltre il 20% | **non passa**: 78,0 mm/s. 609,6; −2,7 (−6,6…−0,1); +0,92%; 0 |
| 44 | **passa**: 730,2 (+9,7); −0,3 (−1,0…+0,1); +0,40%; 0; riposo 7,05 s | **passa**: 729,1; −2,4 (−5,5…−0,1); +0,87%; 0; 7,57 s |
| 54 | **passa**: 949,7 (+8,1); −0,6 (−4,4…+2,1); +0,24%; 0; 8,2 mm/s alla fine (i 30 frame fermi non arrivano in 8 s) | **passa**: 949,9; −2,3 (−8,7…+1,0); +0,76%; 0; 7,13 s |

Stesso esito di T13a; alla 44 e alla 54 stesse cifre, alla 38 (che vibra, D88: non toccata) cambiano i decimi (610,4 contro 610,3; vertici −2,6…−0,1 contro −2,8…−0,3): il giro parte da un altro vertice e le somme in f32 hanno un altro ordine. Controlli a 30 come in T13a (bordo inchiodato 43,2 / 13,6 / 4,7 mm/s; fettuccia senza peso ×1,103 / 1,107 / 1,110; senza fettuccia ×1,119 / 1,139 / 1,118). Rilanciate anche, non chieste: regola 6, abito 44 a 30: passa (+1,57%, riposo 7,08 s); a 20 con le cuciture due volte no (+3,56%, 25 oltre il 20%). Regola 7, corpetto-manica 44 a 30: passa (coppia 0,29 mm, fondo ×1,000, riposo 4,73 s); a 20 due volte passa (0,30 mm, 4,00 s). Come T13a.

**Test** (`mou-sim`): `tests/loops.rs` (19: a mano tubo, copie e centri, piega, pince chiusa e a V, angolo di tre pezzi, maniche a specchio, cordone, catene, classi sulla soglia, peso al bit, giri non del capo rifiutati; proptest `half_a_skirt_closes_into_a_waist_and_a_hem`: mezza gonna di 1–3 pannelli con pince, arricciature, centri piega / cuciti / aperti, specchio acceso o spento, passo 8–22 mm), `tests/loops_common/mod.rs` (`check_loops`: ogni segmento libero, ricalcolato senza `sew::loops`, sta in un solo giro o nelle catene contate; salti solo tra vertici cuciti; `rest` = somma delle corde entro 1e-6 relativo), `tests/loops_no_alloc.rs` (zero blocchi al secondo giro per `loops` + `classify` + `pack_taped`, due capi alternati), `tests/pack.rs` (`bands` = 5 buffer, due lunghezze in più), `tests/gpu_state.rs` (nessun buffer senza fettucce; due buffer da 16 byte con una). "1e-6" è relativo: `rest` è f32.

**Numeri.** `sim/loops_abito` 25 µs a macchina quieta, 70–84 µs con i test del workspace e altri autori che giravano (abito 44 a 15 mm, 5.401 vertici; budget 2 ms, **scelto qui** come per `sim/sew_abito`: voce nuova in `benches/budgets.json` e in `ID_TARGETS`); `sim/sew_abito` non cambia cosa misura. La baseline di `bench.mjs` non è stata registrata.

**Per T13.**
- Invocazioni = `Garment::bands.len()`, non `arrayLength`: i buffer crescono a potenze di due e, senza fettucce, quello di un capo di prima resta (come `links`); con `bands` vuoto la passata si salta e i due buffer possono non esistere.
- I giri non condividono vertici: le invocazioni scrivono `pos`, `disp`, `delta` su vertici diversi.
- Il giro più lungo con fettuccia sui golden ha 67 voci (vita di `gonna-piega` 54); un orlo arricciato ne avrebbe 160–180 (presunto dai giri `Bare` dell'abito).
- Il peso è già in `pos.w` del buffer delle posizioni: nulla da fare nello shader. Coppia cucita attraversata: metà quota a ciascuno dei due vertici.
- Sul fondo manica la fettuccia parte lunga la carta (516 mm alla 44) mentre il bordo nella posa è circa lungo quanto il cordone (passi di 9,4–9,6 mm su segmenti di 15): è lenta finché la rampa non arriva (`rest0 → rest1`), come nella sonda.

**Per T17.**
- **La riga in `drape.rs` è entrata** (`eeccfdf`, dopo D89): campo `loops: Loops` in `DrapeScene` con `pub fn loops(&self) -> &Loops`; in `sew()` dopo `sew(…)`: `loops(&list, &self.slots, &self.sewing, &mut self.loops)`; in `pack()` dopo `set_start`: `self.loops.classify(&self.positions)` e `pack_taped(&PackInput { … }, &self.loops, &mut self.pack_ws, &mut self.next)` al posto di `pack`. Catene aperte: un `tracing::debug!`, nessun errore. `tests/drape_scene.rs`: `by_hand` fa lo stesso e rende anche il capo senza giri; per ogni capo × taglia i giri della scena sono quelli fatti a mano, 1 giro alto sui 5 a specchio (più 2 cordoni su `corpetto-manica`), 0 su `gonna` e `corpetto`, che hanno gli stessi byte di prima delle fettucce. Verdi con la riga: `drape_scene`, `drape_no_alloc`, `drape_protocol`, `app_cloth`, `app_cloth_no_alloc`, `sim_{loops,mesh,pack,place}_golden`, `tool_edit` (regola 2, 400 casi in release), `pdf_golden`, `garments_pdf`, `export_pdf`, `golden`. `Garment` confronta anche `bands` e `band_vertices`: se cambiano i giri cambia la revisione. La scena carica i due buffer nuovi da sola (`ClothState::sync` scrive tutti gli slot).
- Chi inchioda e rilascia un vertice rimette `w` da `Garment::positions`, che ha già il peso (la nota di T13a diceva il contrario perché la sonda pesava lo stato a mano).
- Mezzo capo a specchio spento: nessun giro, nessuna fettuccia, vita senza peso (scivola come prima di D83, presunto dai controlli "senza fettuccia"). `Loops::open_chains` lo dice; se va mostrato all'utente è da decidere.

**Aperto per l'architetto:**
- `gonna` (sopra): deciso da D89, `Bare`. La frase di R11 per il mezzo capo non può leggere `open_chains` (qui è 0: il giro della metà è chiuso).

Non misurato, nessun golden:
- Una vita libera arricciata ("Arriccia" sul bordo vita) è un giro `Cord`: oggi fettuccia senza peso, per D83 alla lettera. Presunto: scivola come la "fettuccia senza peso" della regola 5 (−66 mm). D90 le dà il peso se il coseno è ≥ 0,5: è T06c, **non fatto qui** (`pack.rs` pesa solo i `High`; `Loops::cosine` è già scritto anche per i `Cord`).
- Un giro arricciato solo in parte è `Cord` tutto.
- Le classi si leggono dalla posa di T04: se T20a cambia la posa degli orli la tabella va rilanciata (il test lo fa da solo).

**Non misurato:** GPU e Chrome; l'SDF; 10 mm; tessuti diversi da Tela; regole 6 e 7 a 38 e 54.

**Rosso non mio, visto alla consegna (T06b):** il proptest `a_smooth_outline_is_meshed_well` di `mou-sim/tests/mesh.rs` è fallito una volta su un seme nuovo (angolo minimo 5,6° su un cerchio di raggio 60 mm con due tagli a 0,05 mm l'uno dall'altro) ed è passato alla corsa dopo: `cc 01992162661af9f6fbf0ddd1250d1a95a3577b8c2c50393e9a7c51ee1ebed5b8` (riga per `mesh.proptest-regressions`, non aggiunta: il file non è di questo task). `cargo fmt --check` segnala `mou-core/tests/drape_scene.rs:56` (T12a).

## Da T14 — SDF della pelle (2026-11-26; `e0d86a0`, `8394ced`, `230cd75`, `e21a770`, `8782a28`)

**Firme** (`mou-sim/src/sdf.rs`, nessun `unsafe`, nessuna dipendenza nuova; ingresso `positions: &[Vec3A]`, `triangles: &[[u32; 3]]`, cioè `BodyScene::skin_positions()` e `BodyScene::topology().triangles()`; **non serve una BVH**).
- `SdfBuilder::new()`; `start(&mut self, positions, triangles)` (dispone la griglia e azzera i buffer: 0,2 ms); `advance(&mut self, positions, triangles, max_units: u32) -> bool` (finito?); `advance_within(&mut self, positions, triangles, slice_ms: f64, now: impl Fn() -> f64) -> bool` (unità finché la prossima sta due volte in ciò che resta della fetta: la regola di `DrapeScene`; almeno una); `is_done()`, `is_building()`, `stats() -> &SdfStats`, `grid() -> Option<&SdfGrid>` (solo a griglia finita), `take(&mut self, out: &mut SdfGrid) -> bool` (scambia la griglia finita con `out`: doppio buffer senza allocare).
- `SdfGrid`: `origin() -> Vec3`, `dims() -> [u32; 3]`, `texels() -> &[u16]`, `bytes() -> &[u8]`, `node(i, j, k) -> f32`, `node_position(i, j, k)`, `sample_slope(p: Vec3) -> (valore, pendenza non normalizzata)`, `SdfGrid::build(positions, triangles)` (tutto in una volta, alloca: test e sonde). `impl Collider for SdfGrid`: stesso valore, pendenza resa unitaria (`+Y` dove non c'è pendenza).
- `SdfStats { dims, band_nodes, inside_nodes, overlap_nodes, inverted_nodes, open_rows, skipped_triangles, clipped, units, longest_unit }`. Costanti: `STEP_MM = 6`, `BAND_CELLS = 4`, `BAND_MM = 24`, `TRUSTED_MM = 13,6`, `HALF_STEP = [true, false, false]`, `UNIT_WORK`, `MAX_DIM = 1024`, `MAX_NODES = 2²⁴`. `f32_to_half`, `half_to_f32`.

**Formato della griglia.** Un mezzo float per nodo, texel `i + nx·(j + ny·k)`: sono i byte di una texture 3D `r16float` (`2·nx` byte per riga, `ny` righe per strato, `nz` strati). Il nodo `(i, j, k)` è a `origin + 6·(i, j, k)` mm; l'origine è un multiplo di 6 mm su y e z, e un multiplo di 6 più 3 su x (reticolo fisso: non scivola al cambio di taglia). Valore = distanza dalla pelle in mm, negativa dentro; esatta nei nodi entro 24 mm, `±24` oltre (col segno giusto ovunque). I nodi sulle facce della scatola valgono `+24`: campionare fuori con clamp dà "lontano". Tra i nodi il campo è affidabile entro `TRUSTED_MM` = 13,6 mm dalla pelle (gli otto nodi attorno sono tutti in banda); più in profondità si appiattisce verso −24 e sotto i 24 mm **la pendenza è zero**.

**Metodo del segno: numero di avvolgimento, non la normale.** D67 diceva "segno dalla normale": non regge. Il segno di un nodo è il numero di avvolgimento della pelle attorno al nodo (0 fuori, 1 dentro, 2 dove due parti del corpo si compenetrano), contato lungo la riga del nodo: somma degli attraversamenti con segno della semiretta verso +x. È un intero che non guarda la faccia più vicina, quindi non sbaglia dove la pelle si tocca, si appiattisce su sé stessa o si attraversa; "dentro" = numero > 0, cioè l'unione delle parti. Predicati esatti (`robust`): `orient2d` per "la riga passa nel triangolo" (con la riga spostata di (ε, ε²) quando passa esattamente su uno spigolo o un vertice: conta una volta sola), `orient3d` per "il nodo è prima o dopo il piano". Costo: un byte per nodo durante la costruzione, e dà il segno anche ai nodi lontani.
- Perché non la normale, misurato: su 1.005 corpi casuali, 25 hanno la pelle che si attraversa al piano di simmetria (fino a 10 vertici, 6,37 mm) e 132 hanno nodi in una compenetrazione (fino a 358); degli 8.777 nodi controllati attorno agli attraversamenti, la normale al punto più vicino ne mette **796 dalla parte sbagliata**, l'avvolgimento nessuno. Alle nove taglie la normale sbaglierebbe 0 nodi su circa 44.000; a un estremo dei cursori (sottoseno 640) 43.
- **La pelle si attraversa anche su un corpo dei cursori:** sottoseno 640 (le altre misure della 42): 2 vertici oltre il piano di simmetria (0,13 mm), 206 nodi in compenetrazione. Alle nove taglie e agli altri 15 estremi: nessun attraversamento.
- Limite: dentro una compenetrazione la distanza è dalla faccia più vicina, che è interna al corpo: la profondità è sottostimata (mai il segno). Da fuori il campo è la distanza dall'unione.
- `open_rows > 0` = superficie non chiusa (il segno di quelle righe non vale); `inverted_nodes` = parte rovesciata. Su tutti i corpi provati: 0 e 0.

**Numeri** (Apple M6, release, altri autori che compilavano).
- Griglia: 38 → 166×274×72 = 3,27 M nodi, 6,55 MB; 44 → 170×275×74 = 3,46 M, 6,92 MB; 54 → 178×275×79 = 3,87 M, 7,73 MB (il piano stimava 3 M). Estremi dei cursori 2,99–4,14 M; corpi casuali (pesi oltre i cursori) fino a 7,9 M, 15,8 MB. In costruzione 1 byte per nodo in più: il costruttore tiene 9,8–11,6 MB alle taglie.
- Tempo: `sim/sdf_body` (taglia 44, buffer già cresciuti) **122,7 ms** (budget 400). Con l'orologio: 22–25 fette, la peggiore 5,85 ms; 834–955 unità, la più lunga 0,24 ms. Mille corpi casuali (`--ignored a_thousand_bodies_in_slices`), ogni unità presa come il minimo di tre costruzioni dello stesso corpo: 130,1 ms in media e 201,0 al massimo, avvio 0,47 ms, unità più lunga 0,57 ms; 22.949 fette, la più lunga 5,98 ms, **nessuna oltre 6**. Con l'orologio vero, una costruzione per corpo, a macchina carica (carico 7–14 su 12 core, altri autori): 346 fette su 25.910 oltre 6 ms, la peggiore 58,8 ms. Presumo che sia il processo tolto dalla CPU: la stessa unità rifatta non supera 0,57 ms. Stessi byte comunque si tagli il lavoro; zero allocazioni dal secondo giro (`sdf_no_alloc.rs`).
- Nodi contro la BVH: scarto massimo 0,008 mm (è il mezzo passo del mezzo float a 16–24 mm); segno giusto in tutti i nodi controllati (circa 4.900 per taglia, di cui 2.900 nelle zone difficili).
- **Tra i nodi il criterio del piano (≤ 0,5 mm) non regge a 6 mm**, vedi sotto.

**Scostamento: errore tra i nodi.** Su 10.000 punti per taglia entro 13,6 mm dalla pelle (circa 8.000 su tronco, gambe e braccia): **1,2–1,7% oltre 0,5 mm**, massimo 3,06 mm. Non è un difetto del calcolo ma del passo: l'interpolazione trilineare arrotonda le pieghe del campo (asse dei solchi fuori, asse degli arti dentro) di circa un quarto di passo per il salto della pendenza. Dove sono: cavo dell'ascella, inguine, solco dei glutei, tra mani e addome, asse del polso; su testa, mani e piedi fino a 3,2 mm.
- Ciò che conta per la collisione, dove la tela appoggia (fuori, entro 4 mm): il campo dice la pelle al più 0,86 mm più lontana del vero (1,00 nell'ascella della 54: punta del seno, bordo dell'ombelico) e al più 2,66 mm più vicina (fondo delle pieghe: la tela galleggia). Con lo spessore di 2 mm la tela non entra mai nella pelle.
- Segno tra i nodi: un punto dentro oltre 0,89 mm è dentro anche per il campo; un punto fuori oltre 1,92 mm è fuori anche per il campo (una fessura più stretta di un passo non ha nodi e risulta chiusa).
- Provato a passo 4 mm (stessa banda, nodi sul piano di simmetria, taglie 38/44/54; prova fatta a mano, non è nel repo): oltre 0,5 mm lo 0,2–0,4% dei punti contro lo 0,8–1,2% del passo 6 con lo stesso reticolo, massimo 1,2–1,9; 10,9–12,7 M nodi, 22–25 MB, 295–430 ms. Non chiude il criterio e triplica la memoria: lasciato a 6 mm. Il criterio "≤ 0,5 mm ovunque" non è raggiungibile con una griglia trilineare a passi da collisione: va riscritto come sopra (decisione dell'architetto). I test tengono: quota oltre 0,5 mm ≤ 2,5%, massimo ≤ 4 mm, appoggio entro +1,4 / −3,3 mm, segno entro 1,25 / 3 mm.

**Scelta non prevista dal piano: reticolo spostato di mezzo passo su x.** Il corpo è simmetrico su `x = 0` e i solchi su quel piano (glutei, tra i seni, tra le cosce) lo hanno come asse. La pendenza di un campo trilineare salta attraverso le facce delle celle: con un piano di nodi su `x = 0` il salto cade proprio lì. Con `x = 0` a metà tra due piani di nodi la pendenza attraverso il piano è la differenza di due nodi speculari, cioè zero. `HALF_STEP` è una costante: `[false; 3]` rimette i nodi sul piano (`SdfBuilder::with_half_steps`). **Costa precisione sul piano di simmetria:** i punti oltre 0,5 mm passano dallo 0,8–1,2% (nodi sul piano, sonda a mano su 38/44/54) all'1,2–1,7%, e una fessura sul piano più stretta di 6 mm si chiude.

**Il dato sul solco dei glutei** (`cargo test -p mou-core --release --test sdf_body -- --ignored --nocapture the_slope_in_the_cleft`; punto di riposo di un vertice del centro dietro con la collisione esatta: sul piano di simmetria, a 2 mm da entrambe le pareti; 29–30 quote ogni 5 mm; minimo / mediana / massimo).

| | 38 | 54 |
| --- | --- | --- |
| Distanza esatta (BVH): la direzione gira attraverso il piano di | 40° / 109° / 143° | 37° / 69° / 108° |
| Campo, nodi **sul** piano: gira di | 20° / 106° / 135° | 17° / 69° / 102° |
| — modulo della pendenza | 0,83 / 0,99 / 1,02 | 0,97 / 1,01 / 1,05 |
| — il suo punto di riposo rispetto a quello esatto | −0,7 / 0,0 / +0,2 mm | −0,1 / 0,0 / +0,3 mm |
| Campo, piano **a metà cella** (quello consegnato): gira di | 0° | 0° |
| — direzione rispetto alla bisettrice del solco | 0° / 2° / 18° | 0° / 1° / 9° |
| — modulo della pendenza | 0,37 / 0,60 / 1,00 | 0,59 / 0,83 / 1,00 |
| — il suo punto di riposo rispetto a quello esatto (più fuori) | +1,0 / +4,1 / +5,1 mm | +0,6 / +2,1 / +6,6 mm |
| — valore del campo nel punto di riposo esatto (vero: 2) | −0,81 / −0,43 / +1,17 mm | −0,40 / +0,34 / +1,47 mm |
| — salto più grande altrove, e dove | 5° / 49° / 64°, a x = ±3 mm | 3° / 34° / 54°, a x = ±3 mm |

- Lettura: la distanza esatta spinge un vertice sul piano di simmetria verso sinistra e verso destra alternati, con direzioni che differiscono fino a 143°: è la vibrazione vista dalle sonde. Un campo con i nodi sul piano la riproduce identica. Con il piano a metà cella la pendenza è continua attraverso il piano e punta lungo la bisettrice; è più debole di 1 (mai dividere per il modulo) e la tela appoggia 1–6 mm più in fuori, a ponte sul solco. Restano due salti a ±3 mm, metà di quello esatto e convergenti (spingono entrambi verso il centro).
- **Non verificato:** che la vibrazione sparisca nel solver. È solo il dato sul campo; nessuna sonda è stata rilanciata con `SdfGrid` al posto di `Skin`.

**Verifica di `BodyScene::bvh()`:** serve la **superficie di lavoro**, non la pelle: l'agio se `ease > 0`, altrimenti la forma se `form > 0`, altrimenti la pelle. Un documento nuovo ha `form = 1`, quindi di default è la forma (tra i seni, taglia 44: 8,3 mm dall'albero della scena, 13,4 mm dalla pelle). L'albero della pelle è il campo privato `BodyScene::bvh`, senza accessorio. All'SDF non serve: bastano `skin_positions()` e `topology().triangles()` (test `the_tree_of_the_scene_is_not_of_the_skin`).

**Per T15.**
- Uniformi: `origin` (vec3), `1 / STEP_MM`, `dims` (vec3 u32), spessore. Coordinate di griglia `g = (p − origin) / 6`, limitate a `[0, dims − 1]`; valore = interpolazione trilineare degli 8 texel, nell'ordine x, poi y, poi z, con `a + (b − a)·t` (così coincide con `SdfGrid::sample_slope`). Pendenza = derivata analitica di quella interpolazione, divisa per 6; zero lungo gli assi su cui `g` è stata limitata.
- Consigliato `textureLoad` con 8 letture e interpolazione a mano: nessun campionatore, stessi numeri della CPU, e la texture può essere più grande della griglia (la capacità cresce soltanto: il limite è `dims − 1` dalle uniformi). `textureSampleLevel` con filtro lineare è equivalente a `((p − origin) / 6 + 0,5) / dims`, ma i pesi del filtro sono tipicamente a 8 bit (gradini di circa 0,02 mm: presunto, non misurato) e vuole la texture grande esattamente quanto la griglia.
- Proiezione: `p += (spessore − d) · n` con `n` unitaria. **Non dividere per il modulo della pendenza** (nei solchi scende a 0,37). Dove il modulo è sotto una soglia (campo saturo, oltre 24 mm dentro) non c'è direzione: un vertice finito lì non esce da solo. La forma dentro la pelle arriva a 7 mm all'ascella (10,8 su corpi casuali con il seno che cade, `body_form.rs`): sta nella banda affidabile di 13,6 mm.
- Il test "telo su sfera mai sotto 1,9 mm" con l'SDF di una sfera triangolata: tra i nodi lo scarto è fino a 0,17 mm su una sfera di 100 mm (misurato), quindi con spessore 2 il margine c'è; su una sfera più piccola cresce circa come 9/raggio mm.

**Per T17.**
- `builder.start(skin, tris)` quando cambia la pelle, poi `builder.advance_within(skin, tris, slice_ms, clock)` a ogni aggiornamento finché torna `true`; senza orologio `advance(.., u32::MAX)`. La regola riempie la fetta fino all'orlo (5,98 ms su 6): per avere margine passare 5. A griglia pronta caricare `builder.grid()` (`bytes()`, `dims()`, `origin()`): se non si prende la griglia con `take`, la CPU tiene un solo buffer; durante la ricostruzione la texture resta quella vecchia.
- **La chiave è la pelle, non `BodyScene::revision()`** (che cresce anche con forma e agio, che la pelle non toccano): serve una revisione della sola pelle in `BodyScene` (oggi manca, come notava T03).
- Rifiutare o segnalare se `stats().open_rows > 0`, `skipped_triangles > 0` o `clipped`. Span `drape.sdf` attorno alla fetta (mou-sim non dipende da `tracing`).
- `Collider` di `SdfGrid` è pronto per rilanciare le sonde di T07 al posto di `Skin` (non fatto qui).

**Test:** `mou-sim/tests/sdf.rs` (forme note, proptest su mucchi di tetraedri con vertici sul reticolo, dati cattivi, stessi byte a ogni taglio), `sdf_no_alloc.rs`, `mou-core/tests/sdf_body.rs` (nove taglie, estremi dei cursori, 1.005 corpi casuali: 30–75 s su tutti i core nella suite di default, è il test più pesante del file).

**Presunto, non misurato:** altri portatili (i 122,7 ms sono su M6); il comportamento del solver con questo campo; WASM a runtime (compila; nessuna prova di tempo nel browser).

## Da T14b — sonda: riposo sull'SDF (2026-11-26; `55369ca`)

**In breve. La regola d'arresto non scatta: T14c non parte.** Con il campo consegnato (mezzo passo su x) tutti e cinque i capi sono a riposo secondo D81 entro 8 s a 30 sotto-passi, la 38 compresa: la vibrazione al centro dietro è **sparita** (misurato). Con i nodi sul piano di simmetria c'è ancora, più forte che con la BVH. Tutto **misurato** sul solver di riferimento su CPU, Tela, 8 s, configurazione del prodotto (15 mm, diagonali uguali, ascendente, `ROUNDS_NONE`, compressione ×0,001, fettucce e peso di `pack_taped`, spessore 2 mm); nulla sulla GPU. Nulla è stato corretto né ritoccato.

**I tre numeri di D91 / D92.**
- **N1, distanza minima dalla pelle vera a riposo (soglia ≥ 0,5 mm): passa, minimo 0,78 mm.** Regola 5: 1,57 / 1,51 / 1,33 mm (38 / 44 / 54; a 20: 1,55 / 1,50 / 1,45). Regola 6: 1,43 (1,40). Regola 7: **0,78** (1,01 a 20). Nessun vertice sotto la pelle, né alla fine né alla fine di alcun secondo. Il punto a 0,78: `corpetto-manica` 44, pezzo 0 (davanti), dentro il pezzo, a (−101,5; 1160; +171) mm, 134 mm sopra la vita: la punta del seno; lì il campo vale 1,98 con pendenza 0,91. Due vertici in tutto sotto 1 mm. **Il campo lì dà la pelle 1,22 mm più lontana del vero: più dello 0,86 (1,00) misurato da T14 sui suoi 10.000 punti, sotto il limite 1,5 di D91. Margine sulla soglia: 0,28 mm.** Con i nodi sul piano lo stesso vertice sta a 1,31.
- **N2, riposo della 38 a 30 sotto-passi (D81) sui due reticoli: mezzo passo sì (7,32 s), nodi sul piano no (61,4 mm/s per sempre).** È il caso "si ferma con il mezzo passo e non con i nodi sul piano". Gli altri esiti con i nodi sul piano, così come sono: la 44 a 30 **non** è a riposo (27,8 mm/s, stessa cucitura, e con la BVH lo era); la 54 a 30 non fa i 30 frame (6,8 mm/s alla fine); la 38 a 20 no (94,6 mm/s); abito e manica sì.
- **N3, bordo vita e quota della regola 5: dentro le soglie come con la BVH** (tabella sotto; scarti dalla BVH ≤ 0,3 mm sul bordo e ≤ 0,3 mm sulla quota).
- **Galleggiamento (senza soglia): distanza vera massima di un vertice che il campo tiene** (valore del campo ≤ 2,01): 2,15 / 2,43 / 2,31 mm sulla ruota a 30, 2,30 abito, 2,15 manica; a 20: **3,72** (38, un vertice solo oltre 3) / 2,14 / 2,55, 2,46, 2,27. Mai oltre 4. La definizione non conta la tela tesa a ponte su un solco senza toccare il campo.

**Regole 5–7** (`cargo test -p mou-core --release --test sim_probe -- --ignored --nocapture rest_on_the_distance_field`, 54–65 s; le righe BVH sono rilanciate qui e ridanno le cifre di "Da T06b" al decimale). "Riposo" è D81 alla lettera (30 frame di fila senza vertici sopra 10 mm/s; il tempo è la fine della finestra).

| Regola, capo | Sotto-passi | BVH | SDF consegnato (mezzo passo) | SDF, nodi sul piano |
| --- | --- | --- | --- | --- |
| 5, ruota 38 | 30 | **no**: mai a riposo, 34,0 mm/s. Bordo 610,4 (+10,5); quota −1,0 (−2,6…−0,1); +0,37%; 0 oltre il 20%; coppia 0,22 | **passa**: 610,5 (+10,6); −1,0 (−2,7…−0,3); +0,38%; 0; coppia 0,25; riposo **7,32 s** | **no**: mai, 61,4 mm/s. 610,3; −1,0; +0,36%; 0; 0,24 |
| 5, ruota 38 | 20 ×2 | **no**: mai, 78,0 mm/s. 609,6; −2,7 (−6,6…−0,1); +0,92% | **passa**: 609,7 (+9,8); −3,0 (−7,6…−0,1); +0,93%; 0; 0,06; riposo 6,40 s | **no**: mai, 94,6 mm/s |
| 5, ruota 44 | 30 | passa: 730,2 (+9,7); −0,3 (−1,0…+0,1); +0,40%; 0,09; 7,05 s | passa: 730,3 (+9,8); −0,5 (−1,9…0,0); +0,37%; 0,13; **6,78 s** | **no**: mai, 27,8 mm/s. 730,4; −0,5; +0,38%; 0,31 |
| 5, ruota 44 | 20 ×2 | passa: 729,1; −2,4 (−5,5…−0,1); +0,87%; 7,57 s | passa: 729,3 (+8,8); −2,3 (−4,7…0,0); +0,87%; 0,06; 7,95 s | passa: 729,5; −2,4; +0,85%; 6,33 s |
| 5, ruota 54 | 30 | regola sì, **D81 no**: 949,7 (+8,1); −0,6 (−4,4…+2,1); +0,24%; 8,2 mm/s alla fine, al più 18 frame fermi | passa: 950,0 (+8,3); −0,6 (−4,4…+2,0); +0,23%; 0,08; **7,32 s** | regola sì, **D81 no**: 949,8; −0,7; +0,24%; 6,8 mm/s, al più 17 frame fermi |
| 5, ruota 54 | 20 ×2 | passa: 949,9; −2,3 (−8,7…+1,0); +0,76%; 7,13 s | **D81 sì (7,25 s), lettura della sonda no**: 950,0 (+8,4); −2,5 (−9,3…+0,8); +0,77%; un vertice a 19,3 mm/s nell'ultimo frame (sotto) | passa: 950,0; −2,6; +0,75%; 7,78 s |
| 6, abito 44 | 30 | passa: ordito +1,57%; 0 oltre il 20%; coppia 0,29; 7,08 s | passa: **+1,53%**; 0; 0,29; **6,18 s** | passa: +1,55%; 6,43 s |
| 6, abito 44 | 20 ×2 | **no**: +3,56%, 25 oltre il 20%; 7,38 s | **no**: +3,46%, 21; 6,55 s | **no**: +3,47%, 21; 6,83 s |
| 7, manica 44 | 30 | passa: coppia 0,29 (cucitura K, manica con sé stessa); fili 0; fondo ×1,000; 4,73 s | passa: **0,38** (K); 0; ×1,000; **3,95 s**; 0 sotto la pelle | passa: 0,31; 3,98 s |
| 7, manica 44 | 20 ×2 | passa: 0,30; ×1,001; 4,00 s | passa: **0,51** (K); ×1,001; 3,95 s | passa: 0,45; 4,25 s |

- Sul campo consegnato l'esito di ogni regola è quello della BVH, tranne dove migliora (38, e D81 alla 54) e la riga della 54 a 20 (sotto). La regola 6 a 20 fallisce come prima (D86 lo mette in conto).
- I tempi di riposo sul campo consegnato a 30 sono tutti più corti che con la BVH (ruota 6,78–7,32 contro 7,05–mai; abito 6,18 contro 7,08; manica 3,95 contro 4,73). I 5 s del PLAN restano non rispettati da ruota e abito (T20a).
- La coppia cucita più aperta cresce un poco sul campo (manica 0,29 → 0,38; 0,30 → 0,51 a 20), sempre sotto 1 mm.

**Penetrazione vera** (pelle esatta, a riposo; vertici del capo sotto 2 mm / sotto 1 mm / sotto la pelle; il più vicino). BVH: 0–4 / 0 / 0; 1,94–2,00 mm. Campo consegnato a 30: ruota 179 / 0 / 0 (1,57), 156 / 0 / 0 (1,51), 237 / 0 / 0 (1,33); abito 457 / 0 / 0 (1,43); manica 270 / **2** / 0 (**0,78**). A 20: 153, 158, 248, 400, 286 sotto 2; nessuno sotto 1; 0 sotto la pelle. Circa metà dei vertici in appoggio sta dentro il guscio di 2 mm, quasi tutti di meno di 0,6 mm. Dove sono i più vicini: fianchi laterali (x = ±170…220, sotto la vita), ventre della 54, punta del seno; **non** nelle pieghe concave (lì la tela galleggia). Gli errori di 3 mm tra i nodi stanno dal lato a galla e non contano per il criterio 2.

**Chi resta veloce** (ultimi 60 frame; per passata: quota della velocità lungo la direzione in cui il vertice si sposta nel sotto-passo, in mm/s, media sui sotto-passi; le sei quote sommano alla velocità; "ampiezza" = `|Δ|` della passata, qualunque direzione).
- **38, BVH, 30:** 8 vertici, tutti e 60 i frame, tutti sulla cucitura B (centro dietro, pezzo 1 con la sua copia), cioè 4 coppie cucite a x = 0,0, da 172 a 215 mm sotto la vita (75–118 mm sopra il cavallo), a 1,98–1,99 mm dalla pelle vera; 34,0 / 25,1 / 20,2 / 16,1 mm/s. Quote (media degli 8): `predict` −23,8, `strain` +6,5, `bend` +0,1, `links` 0,0, `bands` 0, **`collide` +41,2**. Ampiezze: `strain` 73, `links` 50, `collide` 64. Coseno con la spinta della pelle: `strain` −0,48, `predict` −0,63, `links` 0,00. A 20: 4 vertici (2 coppie), 78 mm/s, stesso quadro (`collide` +86, `strain` +21).
- **Lettura (misurato):** la velocità nasce in `collide` e viene ribaltata a ogni sotto-passo (`predict` negativo: l'inerzia va contro lo spostamento successivo). **Non nasce tra `links` e `collide` come sospettato:** `links` sposta molto (50–70 mm/s) ma perpendicolare alla spinta della pelle e con quota nulla; chi lavora contro la pelle è `strain` (la tela tirata dentro il solco). I due vertici di una coppia hanno le stesse cifre e restano a 0,00 mm l'uno dall'altro.
- **38 e 44, nodi sul piano, 30:** stessa cosa negli stessi vertici: 4 vertici (2 coppie) della cucitura B a x = 0, 61,2 e 28,3 mm/s alla 38 (`collide` +74,5, `predict` −44,8, `strain` +14,8), 27,9 mm/s alla 44 (`collide` +40,3; `strain` ampiezza 203, coseno −0,74). Il campo lì vale −0,4…−0,7 con pendenza 0,4–0,6 (alla BVH: distanza vera 1,96–2,08).
- **38, campo consegnato:** nessun vertice sopra 10 mm/s nell'ultimo secondo (massimo 6,1; 2,6 alla fine); a 20: 5,8 e 2,0.
- **54, BVH, 30 (gli 8,2 mm/s):** non è una vibrazione. 123 vertici, nessuno veloce per metà dei frame, tutti da 329 a 539 mm sotto la vita (25 sull'orlo, 98 dentro i pezzi, nessuno cucito, nessuno a contatto): quota `predict` +6,2 e il resto zero. È l'orlo che finisce di oscillare (15,9 mm/s al massimo): manca tempo, non c'è una passata che lo sveglia. Sul campo consegnato lo stesso capo si ferma a 7,32 s.
- **54, campo consegnato, 20 ×2 (il vertice a 19,3 mm/s):** un vertice solo del bordo vita (fettuccia alta), sul fianco (x = −163, alla quota della vita), veloce in 1 frame su 60, dopo che D81 era già scattato a 7,25 s. Lì `bands` e `collide` si annullano con ampiezze di 663 e 616 mm/s (coseno −0,98): la fettuccia preme sul fianco e la pelle la rimanda a ogni sotto-passo. Lo stesso disegno, più forte (1.602 contro 1.628 mm/s, un vertice in 12 frame su 60, 13,9 mm/s), con i nodi sul piano a 30. **Presunto:** è la pressione statica della fettuccia vista come due spostamenti opposti, e ogni tanto il loro resto supera la soglia; non l'ho isolato. Con la BVH non compare negli ultimi 60 frame.

**Scostamenti e limiti.**
- Il task chiedeva il solo campo consegnato; le colonne BVH (controllo: stesse cifre di T06b) e "nodi sul piano" (N2) sono in più. I due reticoli sono costruiti per nome con `SdfBuilder::with_half_steps`, non da `HALF_STEP`: la sonda dà gli stessi numeri anche se la costante cambia.
- A `sdf.rs` non è mancato nulla. `Trace` della sonda ha in più `tops` (vertice più veloce a ogni frame).
- "Dove sul corpo" è dato da coordinate e punti di repere (vita dietro, cavallo); la parola "back half" della stampa è solo il segno di z rispetto a metà vita e sui fianchi non dice nulla.

**Non misurato:** GPU; 38 e 54 per le regole 6 e 7 (il seno della 54 è il posto dove T14 trovava l'errore più grande dal lato pericoloso: **N1 è misurato solo sui cinque capi sopra**); la distanza minima durante la caduta (solo alla fine, e "sotto la pelle" alla fine di ogni secondo); tessuti diversi da Tela; oltre 8 s; la distanza dalla pelle dei vertici a ponte sul solco che il campo non tocca.

**Presunto:** che la vibrazione sparisca perché la pendenza del campo consegnato non salta sul piano (è il dato di T14; qui è misurato solo l'esito: ferma con un reticolo, sveglia con l'altro).

## Da T06c — peso sui cordoni alti (2026-11-28; `97b954b`, `ffa713a`)

**In breve. La regola d'arresto scatta: con il peso la vita arricciata non passa la regola 5.** Nessun rimedio cercato; si torna all'architetto. Tutto **misurato** sul solver di riferimento su CPU (`gathered_waist_of_the_pleated_skirt`, 6 s): `gonna-piega` 44, vita aperta ×1,5 e "Arriccia" acceso su ogni pezzo con `SetEdgeSpread` + `SetEdgeGathered` (gli stessi comandi di `a_gathered_waist_is_read_from_the_file`), Tela, 15 mm, diagonali uguali, ascendente, `ROUNDS_NONE`, compressione ×0,001, 30 sotto-passi, `SdfGrid` consegnato, spessore 2 mm, 8 s, i byte di `pack_taped`. Nulla sulla GPU.

**Codice.** `pack.rs`: un giro pesa se `High`, o se `Cord` con `cosine ≥ HIGH_COSINE` (funzione `weighs`); peso con `band_areas(ring, rest0 = carta, BAND_CLOTH_MM)` + `inv_area_with`, come gli alti; riposo del cordone invariato (`rest1` = carta / rapporto). `pack_taped` rifiuta anche `cosine` di lunghezza sbagliata (`Length("loops")`). Test in `mou-sim/tests/loops.rs`: vita e orlo arricciati (vita pesa al bit, orlo no; capovolto si scambiano), soglia esatta (0,5 pesa, 0,5 − 1e-9 no, −0,76 no), `cosine` corto rifiutato. `sim_loops_golden` afferma che nessun golden ha un cordone con coseno ≥ 0,5: byte dei sette golden e PDF golden invariati (test verdi). Nella sonda `Loops::weighs` (giri del capo: la regola di D90; a mano: i non cordoni) decide chi `drape_seen` pesa, e la regola 5 legge il giro con fettuccia più alto, contro `rest1` (il cordone).

| `gonna-piega` 44 | Bordo vita (contro 720,7) | Quota media | Vertici | Lunghezza | Oltre 20% | Coppia più aperta | Riposo D81 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| come tagliata (alto) | 730,3 (+9,7) sì | −0,2 sì | −0,4…0,0 | −0,68% | 0 | 0,06 | 6,95 s — **passa** |
| arricciata, con peso (D90) | **859,9 (+139,2) no** | **−154,6 no** | −193,9…−125,5 | −0,36% | 0 | 6,99 (cucitura C) | 7,03 s — **non passa** |
| arricciata, senza peso | 836,4 (+115,7) no | −944,6 no | −982,3…−906,7 | −1,30% | 0 | 10,90 | mai, 41,1 mm/s — **non passa** |

- Il giro arricciato: 72 vertici, 5 salti, carta 1081,1 mm, cordone 720,7, coseno +0,986 (`Cord`, pesato: 143.782 mm² di tela contro 95.848 della vita non arricciata). Orlo `Bare`, −0,984.
- Il peso conta: senza, la gonna cade dal corpo (quota −945 mm, ancora in moto); con, si ferma 155 mm sotto la vita, a riposo, con il bordo 19% più lungo del cordone.
- **Misurato:** nella posa il bordo è già lungo 732,0 mm, mentre la fettuccia parte da 1081,1 (la carta) e scende a 720,7 con la rampa: per tutta la crescita la fettuccia è lenta di circa il 48% e non tiene. Lo stesso disegno del fondo manica ("Da T06b", Per T13). **Presunto, non isolato:** è lì che la vita scivola; e a riposo il bordo resta a 860 mm perché sui fianchi il giro del corpo è più largo del cordone, o perché la tela arricciata (1,5 volte compressa) non si lascia stringere. Nessuna delle due è misurata.

**Non misurato:** GPU; taglie 38 e 54; 20 sotto-passi; BVH; altri rapporti di arricciatura; tessuti diversi da Tela; un elastico; una vita arricciata con cinturino cucito (non è un bordo libero).

## Da T13 — solver XPBD in compute shader (2026-11-28; `1c35ea8`, `6453f79`, `23b54dc`, `3fd50cd`, `c68c63c`, `ced59ee`, `fb12057`, `1112f05`)

**In breve.** Il solver gira sulla GPU e ricalca l'oracolo passata per passata: dopo 10 sotto-passi le posizioni stanno entro 1,2·10⁻⁴ mm da quelle della CPU su tutti i capi provati (tolleranza 10⁻³), stessi byte su due esecuzioni. `gpu/sim` 3,0–4,5 ms a 50 mila vertici e 15 sotto-passi (budget 8). Cuciture e collisione **non** ci sono (T16, T15): hanno il posto segnato nell'ordine delle passate. Non è collegato al frame (T17). **Misurato** su Metal (Apple M6) con wgpu nativo; **nulla** in Chrome.

**Firme** (`crates/mou-sim/src/gpu/solver.rs`, feature `gpu`; shader in `src/shaders/`):
- `Solver::new(&Device) -> Solver`: sei pipeline con i loro layout, una volta per device.
- `Solver::bind(&self, &Device, &SolverBuffers, vertex_count: u32) -> Result<SolverBindings, SolverError>`: i bind group; quando un buffer è nuovo o cambia `vertex_count`, mai nel frame. `SolverBuffers { positions, vel, disp, delta, indices, tri_rest, tri_order, hinges: Option<HingeBuffers { hinges, vert_hinge_offsets, vert_hinge_entries }>, bands: Option<BandBuffers { bands, band_vertices }>, uniforms, ranges }`. I buffer per vertice sono legati a misura (`vertex_count` elementi, gli offset delle cerniere `vertex_count + 1`): oltre il capo nulla è letto né scritto (provato con elementi di guardia).
- `Plan::write(&Queue, ranges: &Buffer, &Garment) -> Result<Plan, SolverError>`: **a ogni revisione**, anche se i buffer restano. Legge `tri_colors`, `hinges.len()`, `bands.len()`, scrive gli intervalli dei colori nel buffer `ranges` e dà cosa si lancia (`colours()`, `dispatches_per_substep()`). `Plan` è `Copy`, senza heap.
- `write_uniforms(&Queue, uniforms: &Buffer, &cpu::Uniforms)`: i 64 byte di `Uniforms::new(&Fabric, &Settings)`, quando cambiano (crescita e rampa: a ogni passo).
- `Solver::encode(&self, &mut CommandEncoder, &SolverBindings, &Plan, Passes { substeps, link_passes }, Option<ComputePassTimestampWrites>)`: **un passo = una sola compute pass `sim.solve`** (`solver::LABEL`) con tutti i sotto-passi dentro; non crea nulla. `substeps` deve essere quello di `Settings::substeps` con cui sono nate le uniformi (il `dt` sta lì). `link_passes` oggi non è letto da nessuno: lo userà T16.
- `SolverError::{Empty, TooManyVertices, BufferTooSmall, Colours}`; `WORKGROUP_SIZE` = 64; `UNIFORM_BYTES` = 64; `RANGE_STRIDE` = 256; `BAND_SLOT` = 64; `RANGE_SLOTS` = 65; `RANGES_BYTES` = 16.640; `UNIFORM_USAGES`.
- **`gpu/state.rs`** (`ClothState`): possiede `vel`, `disp`, `delta` (`work(Work::{Vel, Disp, Delta})`, `WORKS` = 3, etichette `mou.cloth.{vel,disp,delta}`, potenza di due come gli altri, `WORK_USAGES` = storage + `COPY_DST` + `COPY_SRC`) e i due buffer di uniformi (`mou.cloth.uniforms`, `mou.cloth.ranges`, creati in `new`). `sync` a ogni revisione: riscrive le posizioni (come prima), **azzera `vel`, `disp`, `delta`** (`write_buffer_with`, nessun `Vec`), rifà `Plan`; rilega solver e normali solo se un buffer è nuovo o cambia `vertex_count`. `set_uniforms(&Queue, &Uniforms)`, `encode_solve(&mut CommandEncoder, Passes, Option<ComputePassTimestampWrites>) -> bool` (prima di `encode_normals`, stesso encoder), `plan()`, `StateError::Solver(SolverError)`. `check_limits` chiede anche 2 buffer di uniformi per stage e 1 offset dinamico. `capacity()` conta anche i tre buffer nuovi.

**Passate di un sotto-passo** (ordine di `cpu::substep`; ognuna è un dispatch dentro `sim.solve`; i buffer sono quelli di `PASSES`, un solo gruppo 0):

| Dispatch | Shader, entry | Storage letti → scritti | Uniformi | Invocazione |
| --- | --- | --- | --- | --- |
| predict | `predict.wgsl`, `predict_main` | pos, vel → pos, vel, disp (3) | blocco | vertice |
| strain, uno per colore | `strain.wgsl`, `strain_main` | pos, disp, indices, tri_rest, tri_order → pos, disp (5) | blocco + intervallo | triangolo del colore |
| bend | `bend.wgsl`, `bend_main` | pos, hinges, vert_hinge_offsets, vert_hinge_entries → delta (5) | blocco | vertice |
| apply | `apply.wgsl`, `apply_main` | pos, disp, delta → pos, disp (3) | — | vertice |
| *links (T16)* | — | pos, disp, links → pos, disp (3) | | |
| bands | `band.wgsl`, `band_main` | pos, disp, delta, bands, band_vertices → pos, disp, delta (5) | blocco + intervallo | giro |
| *collide (T15)* | — | pos, disp + SDF → pos, disp (2) | | |
| velocity | `velocity.wgsl`, `velocity_main` | disp → vel (2) | blocco | vertice |

- Al più 5 buffer di storage e 2 di uniformi per passata; limiti di default di WebGPU, nessuna feature, nessun dato immediato.
- **Il colore di un dispatch** è un'uniforme di 8 byte (`first`, `count`) letta a un offset dinamico nel buffer `ranges`: slot `c` ogni 256 byte per i colori dei triangoli, slot 64 per le fettucce (il loro buffer può essere più lungo del capo). Un solo bind group per tutti i colori.
- **Dispatch per sotto-passo:** 2 + colori + 2 se ci sono cerniere + 1 se ci sono fettucce. Abito 44 (5.401 vertici, 10 colori, 1 fettuccia): **15**, quindi 450 a 30 sotto-passi, 300 a 20, 225 a 15. Reticolo da 50 mila (8 colori con `ROUNDS_COMPACT`): 12. T16 aggiunge `link_passes` × colori dei link e T15 uno: l'abito passa le 17 di D77 (16 senza le cuciture). Sono dispatch, non passate: la compute pass è una per passo, quindi **una timestamp query per passo**.
- `disp` e `delta` sono scritti prima di essere letti (nei test partono sporchi). Un capo senza cerniere salta bend e apply; senza fettucce salta bands.
- `finish.wgsl` del piano non esiste: sono `apply.wgsl` e `velocity.wgsl` (buffer diversi, un file per passata).

**Confronto con la CPU** (`tests/gpu_solver.rs`; 10 sotto-passi di un passo da 30, Tela, capi attorno all'origine; CPU = `predict`, `strain_colored`, `bend`, `bands`, `velocity` a mano, senza `links` né `collide`; scarto massimo di una coordinata; tra parentesi quanto si è mosso il vertice più mosso):

| Prova | Vertici, colori | Scarto GPU − CPU, mm |
| --- | --- | --- |
| Reticolo appeso, ondulato 10 e 40 mm, diagonali uguali | 3.266, 7 | 9,2·10⁻⁵ (0,46 e 8,2) |
| Lo stesso a scacchiera | 3.266, 8 | 6,1·10⁻⁵ e 7,8·10⁻⁵ (0,51 e 8,0) |
| Capo di quattro pezzi dalla triangolazione (copia a specchio, piega), teso del 5% su un cilindro | 4.552, 11 | **1,2·10⁻⁴** (5,6) |
| Tubo con fettuccia pesata attraverso la cucitura, giro +0,1% (soluzione intera) | 2.501 | 4,6·10⁻⁵ (la fettuccia sposta 0,50) |
| Lo stesso, giro +2% (moltiplicatore tagliato, D85) | 2.501 | 6,9·10⁻⁵ (6,7) |
| Gonna con piega, copia e centro aperto: vita pesata (3 salti) e cordone all'orlo, rampa 0,5, compressione ×0,001 | 5.043, 9 | 9,2·10⁻⁵ (4,9) |
| Compressione ×0,001, reticolo stretto del 10% in trama | 3.266, 7 | 9,2·10⁻⁵ (1,4; con compressione 1 finisce a 10 mm da lì) |
| Compressione 1, reticolo stretto del 3% | 3.266, 7 | 8,8·10⁻⁵ (3,4) |
| Metrica di partenza schiacciata (`metric0` ≠ carta), crescita 0,3, compressione ×0,001 | 3.266, 8 | 9,2·10⁻⁵ (14,7; a crescita 1 finisce a 14 mm da lì) |
| Un triangolo (niente cerniere né fettucce) | 3, 1 | 9,5·10⁻⁷ |

- Un'unità sull'ultima cifra a 250–500 mm dall'origine vale 3·10⁻⁵ mm: lo scarto è di 1 unità dopo il primo sotto-passo e di 2–4 dopo dieci. **Non sono gli stessi bit della CPU.** Stessi byte su due esecuzioni GPU, posizioni e velocità. La velocità sta entro 0,35 mm/s (lo spostamento dell'ultimo sotto-passo entro 2·10⁻⁴ mm).
- **Causa dello scarto: presunta, non isolata.** wgpu compila MSL con le opzioni di default di Metal (fast-math attivo, visto in `wgpu-hal` 30.0.2), che può fondere prodotto e somma e arrotondare diversamente divisione e radice. Ordine delle operazioni, ordine dei colori e letture/scritture nella stessa passata sono quelli dell'oracolo (riletto riga per riga); nessuna differenza strutturale trovata.
- **Un caso oltre la tolleranza, fuori dai criteri, lasciato come diagnosi ignorata** (`a_buckling_sheet_is_not_compared`): reticolo stretto del 10% con compressione 1 (ogni filo spinge: il telo si imbozza). GPU − CPU 2,0·10⁻³ mm dopo dieci sotto-passi, 3·10⁻⁵ dopo uno, ×1,4–2 a sotto-passo. La CPU contro se stessa, partita con un'unità sull'ultima cifra di una coordinata in un vertice su cento, fa 8,5·10⁻⁴: è lo stato che amplifica l'arrotondamento, non una passata diversa. Tolleranza non toccata; con la compressione del prodotto (×0,001) lo stesso stato dà 9,2·10⁻⁵.
- A 50 mila vertici e coordinate fino a 1.250 mm (unità 1,2·10⁻⁴): 6,1·10⁻⁴ dopo 15 sotto-passi, 8,5·10⁻⁴ dopo 30 (`worstVsCpu` dell'esempio, non affermato).

**Tempi** (timestamp query attorno a `sim.solve`, mediana di 120 passi, nessun campione nullo; Apple M6, Metal, release; **macchina carica**, load 5–8, con le sonde di altri autori: numeri rumorosi, non ritarati). Senza cuciture né collisione: T16 e T15 aggiungono le loro passate e il loro tempo.

| Capo | Sotto-passi | `sim.solve` | Registrare e chiudere l'encoder (CPU) |
| --- | --- | --- | --- |
| Reticolo 50.451 vertici, 100.000 triangoli, 8 colori (`gpu/sim`, budget 8 ms) | 15 | **3,0 ms** (cinque corse: 2,98 / 3,00 / 3,01 / 3,34 / 4,53) | 0,05–0,09 ms |
| lo stesso | 20 | 4,0 ms | 0,06–0,09 ms |
| lo stesso | 30 | 6,0–6,2 ms | 0,09–0,14 ms |
| Abito 44, 5.401 vertici, 9.958 triangoli, 10 colori, 1 fettuccia | 15 | 0,61 ms (una corsa 1,04) | — |
| lo stesso | 20 | **0,79–0,80 ms** | — |
| lo stesso | 30 | **1,20–1,21 ms** | — |

- `gpu/sim`: `cargo run -p mou-sim --features gpu --release --example sim_solve -- --frames 120 --substeps 15` (JSON come `sim_normals`, più `colours`, `substeps`, `dispatchesPerSubstep`, `encodeMs`, `worstVsCpu`); `scripts/checks/bench.mjs` lo lancia al passo 3d contro `gpu/sim` di `budgets.json` (c'era già, 8 ms). Un passo senza timestamp si scarta e `gpuSamples` lo dice; sotto metà dei campioni il controllo fallisce invece di passare a 0 ms.
- Abito: `cargo test -p mou-core --release --test gpu_sim_abito -- --ignored --nocapture`, attraverso `ClothState` (la strada di T17), capo della scena con la sua fettuccia. Solo scritto qui, nessun budget.
- Circa 2,7 µs a dispatch sull'abito e 16 µs sul reticolo da 50 mila: sull'abito il tempo è quasi tutto costo fisso dei dispatch, quindi le passate di T16 e T15 peseranno in proporzione al loro numero (presunto: 30 sotto-passi × 3–5 dispatch in più ≈ +0,3–0,4 ms).

**Allocazioni** (`tests/gpu_solver_no_alloc.rs`, dhat): registrare un passo costa 17 blocchi a 15 sotto-passi e 19 a 30, tutti dentro wgpu (la passata, l'etichetta, i raddoppi della lista dei comandi), uguali con 49 o 50.176 vertici; soglia 24. Scrivere le uniformi (`queue.write_buffer`, 64 byte) 7 blocchi dentro wgpu. Nessun buffer e nessun bind group a regime.

**Per T16 (cuciture).**
- Punto d'innesto: commento `M4-T16` in `Solver::encode`, tra apply e bands. `links.wgsl` sullo schema di `strain.wgsl` (un'invocazione per link del colore, intervallo a offset dinamico): alzare `RANGE_SLOTS` a 129 e mettere i colori dei link negli slot 65–128; in `Plan` i loro workgroup da `Garment::link_colors`; il bind group solo se `Slot::Links` esiste (come `bands`: il buffer può essere di un capo precedente, conta il piano). `Passes::link_passes` è già nell'encoder.
- `SolverSet` (`tests/gpu_common/mod.rs`) non carica `links`: da aggiungere. Il capo di quattro pezzi (`tests/gpu_common/parts.rs`) e la gonna di `loops_common` hanno già le cuciture impacchettate.
- D93 (cordone dalla posa) è solo dati: `band.wgsl` non cambia.

**Per T15 (collisione).**
- Punto d'innesto: commento `M4-T15`, tra bands e velocity. `collide.wgsl`: pos, disp, texture dell'SDF; `friction` e `thickness` sono già nel blocco di uniformi. Il bind group della collisione va rifatto quando cambia la texture, non con il capo.
- I confronti con la CPU vanno tenuti corti e su stati che il telo regge (sopra): `collide` ha due soglie (`depth ≤ 0`, attrito che tiene o scivola) dove un'unità sull'ultima cifra cambia ramo. **Presunto**, non misurato.

**Per T17 (frame).**
- In `encode_sim`, prima delle normali: `state.set_uniforms(queue, &Uniforms::new(&fabric, &Settings { substeps: DRAPE_SUBSTEPS, compression: COMPRESSION_SOFT, growth, ramp, .. }))` e `state.encode_solve(encoder, Passes { substeps: DRAPE_SUBSTEPS, link_passes: DRAPE_LINK_PASSES }, timers.compute_pass(solver::LABEL))`. Un timer in più (`TIMED_PASSES` = 8 basta: renderer, normali, solver).
- **Ogni `sync` con una revisione nuova rimette il capo fermo dov'è impacchettato**: non chiamarlo a metà caduta se il capo non è cambiato.
- Per leggere il riposo: `Work::Vel` e `Work::Disp` hanno `STORAGE` e `COPY_SRC`. Inchiodare e rilasciare un vertice è scrivere `pos.w` (`Garment::positions` ha già il peso).
- Il passo intero è un solo `begin_compute_pass`: registrarlo e chiudere l'encoder costa 0,05–0,15 ms di CPU a 50 mila vertici (misurato nell'esempio, `encodeMs`).

**Non misurato:** Chrome e ogni backend che non sia Metal (gli shader passano naga e la build `wasm32-unknown-unknown` è verde, ma nessun browser li ha compilati: il solver non è nel frame); tessuti diversi da Tela; più di 10 sotto-passi contro la CPU salvo `worstVsCpu`; `scripts/checks/bench.mjs` per intero (il passo 3d è stato provato a mano con lo stesso comando, la baseline non è stata toccata).

## Da T15 — collisione e attrito sulla GPU (2026-11-28; `2acb238`, `b7d1d51`, `60e3abe`, `1b35d41`)

**In breve.** `collide.wgsl` ricalca `cpu::collide` con `SdfGrid` come `Collider`, innestata tra bands e velocity. Dopo 10 sotto-passi GPU − CPU sullo stesso campo ≤ 2,6·10⁻⁴ mm (tolleranza 10⁻³, non toccata). `cpu.rs` e `sdf.rs` non sono stati cambiati. Non è collegata al frame (T17). **Misurato** su Metal (Apple M6), wgpu nativo; **nulla** in Chrome.

**Firme** (`gpu/solver.rs`): `FieldBuffers { uniforms, view }` e `SolverBuffers::field: Option<FieldBuffers>` (`None` = nessuna collisione); `write_field(&Queue, &Buffer, &SdfGrid)` (blocco di `FIELD_BYTES` = 32: `origin`, `1 / STEP_MM`, `dims`); `FIELD_FORMAT` = `R16Float`, `FIELD_USAGES` = `TEXTURE_BINDING | COPY_DST`; `Solver::bind` lega anche il campo se c'è; `Solver::bind_field(&Device, &mut SolverBindings, &SolverBuffers)` rifà **solo** il bind group della collisione; `SolverBindings::collides()`, `clear_field()`. `Solver::encode` non cambia firma: lancia la collisione se è legata. `Plan::dispatches_per_substep()` **non** conta la collisione (è del corpo, non del capo): +1 se `collides()`.
- **`gpu/state.rs`**: `ClothState::set_field(&Device, &Queue, &SdfGrid) -> Result<bool, StateError>` (vero = texture nuova), `collides()`, `field_size()`, `FIELD_GROW_NODES` = 16. La texture 3D (`mou.cloth.field`) e il suo blocco di uniformi sono dello stato. Si crea una texture solo quando la griglia supera quella che c'è su un asse (lati a multipli di 16 nodi, cresce soltanto); altrimenti `write_texture` sul posto: ciò che resta oltre la griglia non è letto (`dims` nelle uniformi). Una griglia vuota toglie la collisione e tiene la texture. Campo e capo vanno e vengono l'uno senza l'altro: `sync` tiene il campo, `set_field` non tocca il capo (né lo rimette fermo). `check_limits` chiede anche `max_texture_dimension_3d` ≥ `MAX_DIM` (1024; default 2048) e una texture campionata per stage.
- Passata: 2 buffer di storage (`pos`, `disp`), 2 di uniformi (blocco, campo), 1 texture 3D legata come float **non filtrabile**, **nessun campionatore**; un'invocazione per vertice. Limiti di default di WebGPU, nessuna feature.

**Lettura del campo: a mano, otto `textureLoad`.** Misurato (`cargo test -p mou-sim --features gpu --release --test gpu_collide -- --ignored --nocapture`; 50.021 punti attorno a una sfera di 100 mm, griglia 44×43×43; la variante col campionatore è `tests/gpu_common/collide_sampled.wgsl`, sei campioni: al campionatore serve il campo sulle due facce della cella per ogni asse per avere la stessa pendenza della CPU):

| | Campo − `SdfGrid::sample` | Una passata − CPU | Costo di un dispatch |
| --- | --- | --- | --- |
| A mano | 1,4·10⁻⁵ mm, 4·10⁻⁷ rad | 7,6·10⁻⁶ mm | 8,1–10,0 µs |
| Campionatore lineare | **0,019 mm**, 1,8·10⁻³ rad | **0,021 mm** | 8,2–8,8 µs |

- Lo scarto del campionatore è quello dei pesi a 8 bit (presunto da T14, ora misurato su Metal): 19 volte la tolleranza già in una passata. Il costo è lo stesso entro il rumore: i due alternati, secondo giro di ciascuno; al primo giro, a GPU ferma, 13–21 µs a mano e 9–13 col campionatore. Nel caso peggiore visto il campionatore risparmia 5–8 µs a dispatch, cioè al più 0,25 ms a 30 sotto-passi su 50 mila vertici. Griglia piccola (170 kB): su quella del corpo i texel letti sono gli stessi per entrambi (non misurato a parte).
- I valori sono gli stessi mezzi float che legge la CPU (`half_to_f32` dei texel), quindi nessuna quantizzazione in più. Normale: la pendenza resa unitaria come `Collider for SdfGrid` (`+Y` sotto 10⁻³⁰; la CPU chiede solo che 1/lunghezza sia finito: la differenza non è raggiungibile con mezzi float); la profondità **non** è divisa per il modulo.

**GPU contro CPU** (`tests/gpu_collide.rs`, Tela, 10 sotto-passi di un passo da 30, stessi byte su due esecuzioni, nulla scritto oltre il capo):

| Prova | Scarto di posizione, mm | Contatti |
| --- | --- | --- |
| La passata da sola, una volta, nuvola di 20.011 punti (spostamenti 0,05 / 2 / 10 mm, attrito 0 / 0,4 / 5) | 7,6·10⁻⁶ | 14.488 spinti, di cui fermi da 0 a 14.414 |
| Reticolo avvolto a riposo su un cilindro di 150 mm (in cima tiene, ai lati scivola, sotto pende) | **1,8·10⁻⁴** | 1.036 nell'ultimo sotto-passo, 13.301 in tutto |
| Telo sdraiato su una sfera, 0,95 mm dentro lo spessore | 3,1·10⁻⁵ | 9 |
| Reticolo appeso contro una sfera, 1,0 mm dentro | 6,1·10⁻⁵ | 12 |
| Reticolo avvolto 0,5 mm dentro lo spessore, tutto | **2,6·10⁻⁴** | 3.266 |

- Le soglie della passata non danno salti: la correzione è continua in `depth = 0` e in "tiene / scivola" (il timore scritto da T13 non si è avverato). Il salto vero è la pendenza attraverso le facce delle celle, ma pesa per la profondità di un sotto-passo.
- **Chi parte dentro lo spessore viene buttato fuori**: 1 mm di correzione in un sotto-passo da 1/1800 s è 1,8 m/s, e il vertice lascia la pelle per decine di sotto-passi. È l'oracolo (la velocità è lo spostamento), non la GPU; riguarda la posa iniziale (T04) e la rampa, non questa passata.

**Criteri.**
- **Telo su sfera** (campo della mesh della sfera, 300 passi): raggio 150 mm → minimo dalla sfera vera **1,906 mm** (criterio 1,9: passa). Raggio 100 mm → **1,892 mm: sotto il criterio**, per l'errore del campo tra i nodi (`STEP² / 8 · 2 / ρ` = 0,09 mm, lato pericoloso di D91), non per la passata: contro la pelle del campo il minimo è 1,994–1,996 in entrambi. Il test tiene 1,9 a 150 mm e 1,85 a 100 mm (guardia dichiarata). I 4–6 µm sotto lo spessore vengono dal non dividere per il modulo della pendenza, che su un campo curvo è poco sotto 1.
- **Piano inclinato** (campo di una lastra ruotata, telo 3×3): fermo a 10° e 20° (3,7·10⁻⁵ e 2,2·10⁻⁵ mm in 2 s, soglia 0,01); scivola a 24° 50,75 mm contro 50,65 esatti, a 35° 302,11 contro 301,45, senza attrito a 10° 213,34 contro 212,86 (+0,2%, soglia 3% come la CPU). La CPU con lo stesso campo dà le stesse cifre.
- Allocazioni (`gpu_solver_no_alloc.rs`, ora con la collisione): 17 blocchi a 15 sotto-passi e 19 a 30, come prima; nessun buffer, texture o bind group a regime.

**Tempi** (`sim.solve`, mediana di 120 passi, 120 campioni validi su 120; Apple M6, Metal, release; load 3–4, numeri rumorosi):

| Capo | Sotto-passi | Con la collisione | Senza, stessa sessione |
| --- | --- | --- | --- |
| Reticolo 50.451 vertici, campo di una lastra da 3,19 M nodi (`gpu/sim`, budget 8 ms) | 15 | **3,09–3,23 ms** | 3,04 |
| lo stesso | 20 | 4,14 ms | — |
| lo stesso | 30 | 6,23 ms | 7,14 (rumore: più del costo della passata) |
| Abito 44, 5.401 vertici, campo del corpo 170×275×74 | 15 | 0,62 ms | 0,97 (primo giro, a GPU ferma) |
| lo stesso | 20 | **0,83 ms** | 0,80 |
| lo stesso | 30 | **1,24 ms** | 1,21 |

- L'esempio `sim_solve` ora ha la pelle di default (`--skin 0` la toglie; `skin`, `fieldNodes` nel JSON): `bench.mjs` non cambia e `gpu/sim` misura con la collisione. `worstVsCpu` 6,1·10⁻⁴ a 15 sotto-passi (come senza). Abito: `cargo test -p mou-core --release --test gpu_sim_abito -- --ignored --nocapture`, campo da `SdfGrid::build(body.skin_positions(), ..)`.

**Per T16.** Il punto d'innesto dei link è prima di bands, invariato. `SolverSet::field` (`tests/gpu_common`) va messo prima di `bind`.

**Per T17.** `state.set_field(device, queue, builder.grid())` quando la griglia è pronta (scrive 7 MB: mai nel frame di simulazione, mai a metà di una fetta); prima del primo campo il capo cade senza pelle (`collides()` falso). Conteggio dei dispatch: `plan.dispatches_per_substep() + u32::from(state.collides())`.

**Non misurato:** Chrome e ogni backend non Metal (precisione di `textureLoad` è per specifica esatta, quella del campionatore no); il costo sul campo del corpo separato dal resto del passo; campi con `dims` di un solo nodo su un asse (il codice li regge come la CPU, nessuna prova); `scripts/checks/bench.mjs` per intero.

## Da T20a — orli posati e partenza dei cordoni (2026-11-28; `ad0a3b4`, `5243048`, `e438fed`, `8bf8a90`, `226fe17`)

**In breve. I 5 s non sono rispettati: la regola d'arresto scatta e la decisione torna all'utente. D93 passa, (a) e (b): resta nel codice.** Tutto **misurato** sul solver di riferimento su CPU nella configurazione del prodotto (Tela, 15 mm, diagonali uguali, ascendente, `ROUNDS_NONE`, compressione ×0,001, 30 sotto-passi, `SdfGrid` consegnato, fettucce e peso di `pack_taped`, 8 s, crescita e cuciture in 1,5 s); "sotto la pelle" è sempre contro la pelle vera (BVH). Nulla sulla GPU. Nessuna soglia ritoccata, nessun rimedio cercato oltre la posa.

**La posa senza conoscere la pelle non si può fare (misurato prima di scrivere codice).** `PlaceInput` sa solo del pezzo sul corpo. Sotto la linea d'orlo di una fascia in vita (ruota, abito) i fianchi sporgono più di qualunque cosa il pezzo sappia: un orlo appeso dritto in giù parte fino a 65 mm sotto la pelle (glutei), e lungo la pendenza che il corpo ha sulla linea d'orlo fino a 45 mm (serve un cono di 24° dove la tangente ne dà 7–10). Anche `gonna-piega` (linea d'orlo ai fianchi): 23 mm. Quindi la posa nuova **riceve la pelle**: un ingresso in più, `place_piece_on(&PlaceInput, &dyn Collider, &mut PlaceWorkspace, &mut Placed)`. **`PlaceInput`, `place_piece` e `pack_taped` hanno la firma di prima e `drape.rs` non è toccato**: senza pelle (`place_piece`, cioè la scena di oggi) non si appende nulla e la posa è quella di T04, al bit (misurato: stessi byte di posizioni e `metric0` sui 5 golden × 3 taglie contro il codice di prima).

**Cosa fa `place_piece_on`** (`mou-sim/src/place.rs`, "A lengthened hem hangs").
- *Quali orli:* quelli che `drop_hem` ha allungato, letti dal solo contorno finale: i tratti tra uno prolungato alla fine e il successivo prolungato all'inizio (`prolonged_mm`, che regge anche dopo `spread`). Un contorno senza prolungamenti (o un'apertura) non appende nulla.
- *La striscia:* il pezzo sul corpo è allungato da una striscia che pende dalla linea d'orlo, una riga ogni 15 mm di orlo e una fila ogni 15 mm di caduta (`HANG_STEP_MM`). Ogni riga scende una fila alla volta nel piano verticale della normale del corpo in quel punto: dritta in giù se è libera dalla pelle di 0,5 mm (`HANG_CLEAR_MM`), altrimenti inclinata in fuori del minimo che basta (bisezione, 12 passi). Quindi la tela si appoggia su ciò che sporge (fianchi), pende dritta dall'ultimo punto, non rientra, e l'ordito parte lungo quanto la carta. Le direzioni in fuori girano in un verso solo lungo l'orlo: due righe vicine non si incrociano dove il corpo è incavato. Le due estremità tengono la normale del loro angolo: il pezzo oltre la cucitura appende il suo orlo lungo la stessa linea (coppie a 0,00000 mm); un'estremità sul centro resta in x = 0.
- *Le mappe:* φ è quella di T04 (due mappe armoniche su un poligono convesso), ma sul pezzo così allungato. Ciò che resta da crescere è solo l'apertura.
- *Fuori dalla pelle:* un vertice della mesh cade tra righe e file, e lì la pelle non è piana (davanti delle cosce: fino a 3 mm): chi parte a meno di 0,5 mm è spostato lungo la pendenza del campo, prima di prendere la metrica. **In più**, con la pelle nota nessun vertice di nessun pezzo parte sotto: i vertici nati dal corpo che la forma mette sotto la pelle (ascella) escono fino a 0,5 mm dal campo.
- `PlaceStats` ha due campi in più: `hems` (orli appesi) e `blocked` (passi che nessuna direzione libera: vanno dritti in giù e si contano).

**Partenza** (`sim_place_golden`, `every_mirrored_garment_starts_outside_the_skin`; 5 golden × 38 / 44 / 54). Nessun NaN, 0 triangoli ribaltati, 0 vertici fuori dal pezzo, 0 passi bloccati, coppie sulle linee condivise a 0,00000 mm ovunque.

| Capo | Sotto la pelle vera | Il più vicino, mm | Più schiacciato, area / lato (T04) | Più stirato | Vertici del corpo spostati fuori (al più) |
| --- | --- | --- | --- | --- | --- |
| gonna-piega | 0 / 0 / 0 | 1,94 / 1,93 / 1,89 | ×0,64 / 0,54 / 0,49 e ×0,66 / 0,62 / 0,59 (×0,19–0,21 / ×0,30) | ×1,20 | 0 |
| corpetto-piega | 0 / 0 / 0 | 1,63 / 1,27 / 0,97 | identità | — | 0 / 2 (0,23 mm) / 6 (1,55) |
| gonna-ruota | 0 / 0 / 0 | 1,89 / 1,93 / 1,49 | ×0,27 / 0,30 / 0,33 e ×0,36 / 0,39 / 0,42 (×0,014–0,018 / ×0,05) | ×1,47 | 0 |
| corpetto-manica | 0 / 0 / 0 | 1,50 / 0,82 / 0,86 | come T04 (×0,35–0,55) | ×1,23 | 0 / 2 (0,09) / 11 (2,06) |
| abito | 0 / 0 / 0 | 1,50 / 0,85 / 0,72 | ×0,27 / 0,30 / 0,32 e ×0,35 / 0,39 / 0,41 (×0,015–0,018 / ×0,05) | ×1,47 | 0 / 1 (0,07) / 6 (2,15) |

Con `place_piece` (senza pelle, a 15 mm) restano sotto la pelle 4 vertici di `corpetto-manica` 54 e 2 di `abito` 54 (0,78 mm): è la forma con la vestibilità all'ascella, c'era già. Lo schiacciamento che resta sulla ruota è il ventaglio (all'orlo la carta è 3,3 volte il corpo); su `gonna-piega` è la svasatura dei fianchi, che sulla carta prosegue e nella posa pende dritta (limite dichiarato, sotto).

**Regola 2 sulla configurazione del prodotto** (`sim_probe`, `hems_hung_from_the_body`, 33 s). Riposo = D81. Sotto la pelle vera: 0 alla partenza e alla fine di ogni secondo, in tutte le righe; triangoli oltre il 20%: 0 in tutte le righe.

| Capo | Riposo, posa T20a | Riposo, posa T04 | Orlo davanti / dietro (≤ 15 mm) | Massima velocità a fine secondo, mm/s (T20a) | In moto a 5 s (T20a) |
| --- | --- | --- | --- | --- | --- |
| gonna-ruota 38 | **5,88 s no** | 7,32 s | 0,1 mm | 233 92 34 20 13 7 3 1 | 20 vertici su 3.669 (13 mm/s), 481–529 mm sotto la vita, 8 sull'orlo, pezzo dietro |
| gonna-ruota 44 | **6,77 s no** | 6,78 s | 2,7 mm | 356 133 73 43 19 11 4 2 | 140 su 3.917 (19 mm/s), 303–532 mm sotto la vita, 14 sull'orlo, nessuno su cucitura, pezzo dietro |
| gonna-ruota 54 | **6,58 s no** | 7,32 s | 4,8 mm | 249 177 55 28 13 10 6 4 | 32 su 4.429 (13 mm/s), 478–528 mm, 15 sull'orlo, pezzo dietro |
| corpetto-manica 44 | 4,45 s sì | 3,80 s | — | 86 33 13 5 3 5 3 1 | nulla |
| abito 44 | **6,93 s no** | 6,18 s | 4,9 mm | 201 164 57 26 17 9 6 4 | 115 su 5.401 (17 mm/s), 406–550 mm, 26 sull'orlo, dietro della gonna |
| gonna-piega 44 | **6,53 s no** | 6,95 s | 6,3 mm | 158 86 31 23 11 10 3 2 | 3 su 3.266 (11 mm/s), 588–609 mm, 2 sull'orlo |

- **La regola d'arresto dei 5 s scatta** (ruota 44 a riposo in 6,77 s). Non ho toccato né la soglia di D81 né la durata della crescita.
- **Cosa resta in moto:** l'ultimo terzo della gonna (orlo e tela sopra l'orlo, quasi sempre il dietro), a 11–19 mm/s, nessuna cucitura, nessun vertice a contatto. La velocità massima si dimezza circa ogni secondo dai 3 s in poi, **con tutte e due le pose**: la coda è la stessa (44: 43 → 19 → 11 con T20a, 47 → 23 → 8 con T04). La posa nuova dimezza le velocità dei primi due secondi (233 contro 425 mm/s a 1 s alla 38) ma non accorcia la coda. **La presunzione di D80 ("gli orli posati tolgono l'oscillazione") è falsa per i 5 s**: misurato. **Presunto, non isolato:** che il tempo lo decida lo smorzamento del solver sull'ultima oscillazione dell'orlo, e non la crescita (anche `gonna-piega`, che non ha aperture, impiega 6,53 s).
- L'orlo della ruota è in quota tra davanti e dietro (0,1 / 2,7 / 4,8 mm; soglia 15).

**Regole 5, 6, 7** (`rest_on_the_distance_field`, dal campo consegnato e dalla posa nuova; 81 s). **Restano passate a 30 sotto-passi.**

| Regola, capo | 30 sotto-passi, campo consegnato | 20 ×2 |
| --- | --- | --- |
| 5, ruota 38 | passa: bordo 610,5 (+10,6); quota −0,3 (−0,6…0,0); +0,38%; 0 oltre il 20%; coppia 0,05; riposo 5,88 s | passa: 610,4; −0,7; +0,92%; 5,88 s |
| 5, ruota 44 | passa: 730,2 (+9,7); −0,2 (−0,7…0,0); +0,38%; 0; 0,18; 6,77 s | passa: 730,2; −0,4; +0,87%; 5,55 s |
| 5, ruota 54 | passa: 950,4 (+8,7); −0,4 (−1,8…+0,5); +0,29%; 0; 0,06; 6,58 s | passa: 950,6; −0,9; +0,79%; 6,62 s |
| 6, abito 44 | passa: ordito +1,47%; 0; coppia 0,27; 6,93 s | **no** (come prima): +3,40%, 22 oltre il 20%; 7,83 s |
| 7, manica 44 | passa: coppia 0,25 (K); fili 0; fondo ×1,000; 0 sotto la pelle; riposo 4,45 s | passa: 0,77 (K); ×1,001; 3,43 s |

- N1 (distanza minima dalla pelle vera a riposo, soglia 0,5): 1,41 / 1,48 / 1,52; 1,45; **0,84** (stesso vertice di T14b, punta del seno).
- **Da guardare, senza soglia:** il vertice più lontano tra quelli che il campo tiene è salito a 4,18 / 4,47 / 3,67 mm sulla ruota e 4,35 sull'abito (T14b: 2,15–2,43), con 4–10 vertici oltre 4 mm. Non so dove sono né perché: non guardato.
- **Controlli, non il prodotto:** dalla posa nuova, sulla pelle esatta (BVH) la ruota 38 e 44 e l'abito non arrivano a riposo (44: due vertici della cucitura del centro dietro a x = 0, 197 mm sotto la vita, 15 mm/s per sempre: la vibrazione di T14b, che con la BVH c'era solo alla 38); con i nodi sul piano idem. Sul campo consegnato tutti a riposo.

**D93** (`sew.rs`: `Sewing::set_start` dà a ogni pezzo di cordone la distanza in posa; `pack.rs`: `rest0` della fettuccia di un giro `Cord` = lunghezza del giro in posa, sommata come la somma `cpu::bands`; `rest1` invariato; il peso di D90 resta contato sulla carta). Per un giro tutto arricciato è la somma dei suoi pezzi di cordone; un tratto non arricciato di un giro `Cord` parte anche lui dalla posa.

| | Bordo (limite 740,9) | Quota (±15) | Vertici | Oltre 20% | Coppia | Riposo D81 | Esito |
| --- | --- | --- | --- | --- | --- | --- | --- |
| (a) vita arricciata ×1,5, `gonna-piega` 44, con peso | 730,4 (+9,7) | −11,4 | −18,5…−6,9 | 0 | 0,65 | 5,63 s | **passa** |
| stessa, orlo come T04 (solo D93) | 729,9 (+9,2) | −12,7 | −27,7…−5,4 | 0 | 0,64 | 6,33 s, ma un vertice a 10,0 mm/s all'ultimo frame | regola sì, lettura della sonda no |
| stessa, senza peso | 837,5 | −941 | | 0 | 10,85 | mai | no (D90 serve) |
| prima di D93 (T06c) | 859,9 (+139,2) | −154,6 | | 0 | 6,99 | 7,03 s | no |
| (b) regola 7, `corpetto-manica` 44 | fondo ×1,000 | | | 0 | 0,25 (K) | 4,45 s | **passa** |

- Nella posa il bordo della vita arricciata è 732,0 mm e la fettuccia va da 732,0 a 720,7 (prima da 1081,1); il fondo manica da 332,7 a 322,5 (prima da 516,0).
- **Margine di (a) sulla quota: 3,6 mm.** Misurata solo la 44, Tela, rapporto 1,5.
- (b) passa: **D93 non si ritira.** `gatheredRim` in T18 non serve per questo caso (decisione dell'architetto).

**Byte.** PDF golden: stessi byte (test verdi). Capo impacchettato: con D93 cambia `corpetto-manica` alle tre taglie (`rest0` dei cordoni e delle due fettucce `Cord`), anche nella scena di oggi; gli altri golden nella scena restano agli stessi byte **finché la scena chiama `place_piece`**. Quando chiamerà `place_piece_on` cambieranno i capi con orlo allungato (`gonna-piega`, `gonna-ruota`, `abito`: posizioni e `metric0`) e, per i soli vertici spostati fuori dalla pelle, `corpetto-piega` 44 / 54 e `corpetto-manica` 44 / 54; `corpetto-piega` 38 resta al bit. Zero allocazioni al secondo giro (`place_no_alloc`, `pack_no_alloc`, `sew_no_alloc`), stessi byte a ogni esecuzione e da un workspace usato (test). `sim/place_abito` ora misura `place_piece_on` con il campo: **3,7 ms** (budget 20).

**Per T17 (`core`, `drape.rs`).** Una riga: in `place()` chiamare `place_piece_on(&place, field, &mut self.place_ws, &mut slot.placed)` con l'`SdfGrid` della pelle dello stesso corpo (`&SdfGrid` è un `&dyn Collider`). Serve che il campo sia pronto **prima** della fase `Place` e che un corpo nuovo rifaccia la posa. Finché non c'è, il prodotto ha la posa di T04 e D93. `PlaceStats::blocked` > 0 non è un errore: conviene un `tracing::debug!`.

**Per T20b.** (1) I 5 s non vengono dalla posa: sulla GPU ci si aspetti gli stessi 5,9–6,9 s (**presunto**). (2) Ciò che cresce ancora: il ventaglio (ruota e abito, area ×0,27–0,33 alla partenza) e colmo e fondo della manica (come T04). (3) Il fondo manica parte dalla posa: la rampa lo porta da 332,7 a 322,5, non più da 516.

**Limiti dichiarati.** La striscia pende in giù qualunque sia il drittofilo (una manica allungata su un braccio in fuori pende dal braccio, non lo prosegue: nessun golden lo prova). Un orlo che sulla carta svasa (`gonna-piega`: i fianchi proseguono inclinati) pende comunque dritto: la larghezza all'orlo cresce ancora di ×1,4 nel tempo. Un orlo diviso da una pince che si apre sull'orlo non si appende: il pezzo parte come senza pelle (scelta: nessun pezzo così è stato provato). La distanza dalla pelle è quella che dice il collisore: con `SdfGrid` il campo può dare la pelle fino a 1,5 mm più lontana del vero (D91), per questo 0,5 + 2 mm.

**Non toccato e da sistemare da chi ne è padrone:** il commento di `Band::rest0` in `cpu.rs` dice ancora che per un cordone è la carta.

**Non misurato:** GPU; regola 2 su `abito` e `corpetto-manica` a 38 e 54; la vita arricciata ad altre taglie; tessuti diversi da Tela; orli allungati di maniche; `place_piece_on` con la BVH come collisore nella sonda (la posa è sempre fatta con il campo).

## Da T16 — cuciture e cordoni sulla GPU (2026-11-28; `783f7fe`, `96775f0`, `01a83a8`, `30f6195`, e il test dello stato)

**In breve.** `sew.wgsl` ricalca `cpu::links`, innestata tra apply e bands: il passo sulla GPU ora è completo. Dopo 10 sotto-passi GPU − CPU ≤ 2,4·10⁻⁴ mm (tolleranza 10⁻³, non toccata) con una e con due passate, anche a passo completo sul campo; stessi byte su due esecuzioni. **Prima caduta intera sulla GPU:** `gonna-piega` 44 e `corpetto-piega` 44 arrivano a riposo con gli stessi numeri della CPU (sotto). `cpu.rs` non è stato cambiato. Non è collegato al frame (T17). **Misurato** su Metal (Apple M6), wgpu nativo; **nulla** in Chrome.

**Firme** (`gpu/solver.rs`):
- `SolverBuffers::links: Option<&Buffer>` (i `Link` da 16 byte, ordinati per colore; `None` se il capo non ha mai avuto link). `ClothState` passa `Slot::Links` da sé: per T17 non cambia nulla (provato in `tests/gpu_state.rs`: cuce il capo che ha link, e un capo senza link non è cucito da quelli rimasti nel buffer).
- `Plan::write` legge anche `link_colors` (errore `Colours` se sono più di 64 o non crescenti; un capo senza link non ha colori). `Plan::link_colours()`.
- **`Plan::dispatches_per_substep(link_passes: u32, collides: bool)`**: firma cambiata, ora conta tutto: 2 + colori dei triangoli + 2 se ci sono cerniere + `link_passes` × colori dei link + 1 se ci sono fettucce + 1 se `collides`. Chi lo chiamava con `+ u32::from(collides())` passa i due argomenti.
- `Passes::link_passes` ora è letto: tante volte tutti i colori dei link, in ordine (0 = capo scucito).
- `LINK_SLOT` = 65, `RANGE_SLOTS` = 129, `RANGES_BYTES` = 33.024: i colori dei link stanno negli slot 65–128 del buffer `ranges`, un solo bind group a offset dinamico come per i triangoli.
- Passata: `sew.wgsl`, `sew_main`, un'invocazione per link del colore; **3 buffer di storage** (`pos`, `disp`, `links`), 2 di uniformi (blocco + intervallo). Legge `ramp` e `alpha_link`. Il bind group esiste se esiste il buffer; chi decide è il piano (come per le fettucce).

**GPU contro CPU** (`tests/gpu_sew.rs`; Tela, 10 sotto-passi di un passo da 30, compressione ×0,001; CPU = `cpu::substep_tuned` intero con `Tuning::link_passes`; scarto massimo di una coordinata, una passata / due passate):

| Prova | Vertici, link (colori) | Scarto, mm | Note |
| --- | --- | --- | --- |
| Capo di quattro pezzi di `gpu_common/parts.rs` (cuciture aperte fino a 382 mm + cordone), `rest0` dalla posa, rampa 0,01 | 4.552, 86 (2) | **2,4·10⁻⁴** / 2,4·10⁻⁴ | il link più lontano dalla sua lunghezza: 3,82 → 0,90 / 0,69 mm; una e due passate distano 0,54 mm |
| Gonna di `loops_common`: 3 cuciture, cordone all'orlo con la sua fettuccia, fettuccia pesata in vita; pezzi ristretti dell'1%, rampa 0,2 | 5.043, 243 (3) | 6,1·10⁻⁵ / 6,1·10⁻⁵ | una e due passate distano 1,17 mm |
| **Passo completo**: la stessa gonna attorno a un cilindro di 189 mm, sul suo campo, ogni vertice allo spessore | 5.043, 243 (3) | **2,3·10⁻⁴** / 2,3·10⁻⁴ | senza pelle la CPU finisce a 5,99 mm da lì |
| Link senza direzione o senza capo libero: due teli sovrapposti cuciti chiusi, due vertici inchiodati a 20 mm chiesti a 5, cordone da un inchiodato, coppia coincidente chiesta a 3 mm | 882, 25 (1) | 1,5·10⁻⁵ | inchiodati e coppie chiuse fermi al bit, nessun NaN |

- La velocità sta entro 0,38 mm/s. Il capo di `parts.rs` **non ha fettucce** (il task lo descriveva con): cuciture, cordone e fettucce insieme sono nella gonna.
- Con rampa 0,05 sullo stesso capo (19 mm chiusi nel primo sotto-passo) lo scarto sale a 7,0·10⁻⁴: è lo stato violento che amplifica l'arrotondamento (come il telo imbozzato di T13), non la passata. Nel prodotto la rampa cresce in 1,5 s.
- **Un link di lunghezza nulla con riposo > 0 non ha direzione**: finché i due vertici coincidono al bit non si muove (oracolo e GPU uguali); se si separano di un'unità sull'ultima cifra parte lungo il rumore, e allora GPU e CPU divergono (visto: 0,09 mm in 10 sotto-passi, in un test costruito male e poi corretto). Nel prodotto riguarderebbe solo un pezzo di cordone di lunghezza nulla in posa: nessun golden ne ha.
- In `tests/gpu_solver.rs` la CPU ora risolve anche `links`; il capo di quattro pezzi lì è impacchettato senza link (quello cucito è in `gpu_sew.rs`).

**Prima caduta intera sulla GPU** (`cargo test -p mou-core --release --test gpu_drape_fall -- --ignored --nocapture`, 6 s; **misurato su `96775f0`**, cioè con la scena che chiama ancora `place_piece`, la posa di T04, non quella appesa di T20a). Capo = `engine.scene().drape.garment()` (15 mm, fettucce e peso di `pack_taped`), Tela, 30 sotto-passi, cuciture una volta, compressione ×0,001, `SdfGrid::build` della pelle, crescita e rampa in 1,5 s, fermato al riposo D81 (30 frame; velocità lette a ogni frame). La stessa caduta rifatta con `cpu::step` sullo stesso capo e campo. Distanza dalla pelle **vera** (BVH del corpo, segno dalla normale interpolata).

| Capo 44 | | Riposo D81 | Riposo a 4 letture ogni 8 frame | Coppia più aperta (≤ 1 mm) | Minimo dalla pelle vera (≥ 0,5 mm) | Sotto 0,5 / sotto la pelle |
| --- | --- | --- | --- | --- | --- | --- |
| `gonna-piega` (3.266 vertici, 151 coppie, 1 fettuccia; 17 dispatch a sotto-passo) | GPU | **6,95 s** | 6,93 s | **0,061 mm** | **1,340 mm** | 0 / 0 |
| | CPU | 6,95 s | 6,93 s | 0,057 mm | 1,341 mm | 0 / 0 |
| `corpetto-piega` (1.372 vertici, 139 coppie, 1 fettuccia; 19 dispatch) | GPU | **2,38 s** | 2,13 s | **0,175 mm** | **1,287 mm** | 0 / 0 |
| | CPU | 2,32 s | 2,13 s | 0,174 mm | 1,288 mm | 0 / 0 |

- Tutti i numeri attesi tornano. Scarto GPU − CPU: coppia +0,005 e +0,001 mm, pelle −0,001 e 0,000 mm, riposo 0 e +0,07 s (4 frame). I 6,95 s della gonna sono quelli della sonda di T20a nella colonna "posa T04" (6,95 s); con la posa appesa la sonda dà 6,53 s: quando la scena chiamerà `place_piece_on` il numero si muoverà. I 5 s del PLAN restano non rispettati dalla gonna (già noto, T20a).
- Stessi numeri su tre esecuzioni (la GPU è deterministica).
- **Cosa questa caduta non prova:** nei due capi le cuciture partono chiuse (coppia più aperta in posa 4·10⁻⁸ mm) e non c'è nessun cordone: le cuciture *tengono*, non si *chiudono*, e la rampa non lavora. Chiusura e cordoni sono provati solo in `gpu_sew.rs` (10 sotto-passi). "La V si chiude" del piano (pince a V) non è misurato: nessun golden ne ha una.
- Il test guida `Solver` su buffer suoi e non passa da `ClothState`: le posizioni dell'applicazione non si possono rileggere (`VERTEX_USAGES` non ha `COPY_SRC`). Per T17: il riposo si legge da `Work::Vel`; se servono le posizioni sulla CPU (golden di caduta, T19) va deciso come.

**Tempi** (`sim.solve` a passo completo, mediana di 120 passi, 120 campioni validi su 120; Apple M6, Metal, release; load 3–5, numeri rumorosi):

| Capo | Sotto-passi × cuciture | Dispatch a sotto-passo / a frame | `sim.solve` |
| --- | --- | --- | --- |
| Reticolo 50.451 vertici, 650 pezzi di cordone in 3 colori, campo di 3,19 M nodi (`gpu/sim`, budget 8 ms) | 15 × 1 | 16 / 240 | **3,21–3,30 ms** (3,16 senza pelle) |
| lo stesso | 20 × 2 | 19 / 380 | 4,35 ms |
| lo stesso | 30 × 1 | 16 / 480 | 6,35 ms |
| Abito 44, 5.401 vertici, 10 colori, 3 colori di link, 1 fettuccia, campo del corpo | 15 × 1 | 19 / 285 | 0,73–1,04 ms |
| lo stesso | 20 × 2 | 22 / 440 | **1,04–1,50 ms** |
| lo stesso | 30 × 1 | 19 / 570 | **1,47–1,50 ms** |

- L'abito ha **19 dispatch a sotto-passo**, non i 17 di D77: 3 colori di link. `gonna-piega` 17 (510 a frame), `corpetto-piega` 19 (570).
- L'esempio `sim_solve` ora ha un cordone sui due lati e sul fondo del reticolo (raccoglie dell'1%) e `--link-passes` (default 1); nel JSON `links`, `linkColours`, `linkPasses`. `bench.mjs` non cambia: `gpu/sim` misura il passo completo. `worstVsCpu` 3,7·10⁻⁴ a 15 sotto-passi, 6,1·10⁻⁴ a 30.
- Abito: `cargo test -p mou-core --release --test gpu_sim_abito -- --ignored --nocapture` (attraverso `ClothState`, cuciture una volta, due a 20).

**Allocazioni** (`tests/gpu_solver_no_alloc.rs`, ora con due colori di link risolti due volte e la pelle: 16 dispatch): 19 blocchi a 15 sotto-passi e 21 a 30, tutti di wgpu, uguali con 49 o 50.176 vertici; soglia 24 invariata. Nessun buffer, texture o bind group a regime.

**Per T17.** `state.encode_solve(encoder, Passes { substeps: DRAPE_SUBSTEPS, link_passes: DRAPE_LINK_PASSES }, ..)` ora cuce; conteggio: `plan.dispatches_per_substep(DRAPE_LINK_PASSES, state.collides())`. **Per T16b.** 20 × 2 contro 30 × 1: abito 440 contro 570 dispatch a frame, tempi sopra (sull'abito non distinguibili nel rumore di oggi; sul reticolo 4,35 contro 6,35 ms).

**Scostamenti.** (1) Firma di `dispatches_per_substep` cambiata (due argomenti) invece di aggiungere un metodo. (2) Il confronto a 0,001 mm con cuciture, cordone e fettuccia è su due capi (quello di `parts.rs` non ha fettucce). (3) `cylinder` spostata da `tests/gpu_collide.rs` a `tests/sdf_common`. (4) La caduta intera non passa da `ClothState` (sopra).

**Non misurato:** Chrome e ogni backend non Metal (la build `wasm32-unknown-unknown` è verde e lo shader passa naga, ma nessun browser l'ha compilato); più di 10 sotto-passi contro la CPU posizione per posizione (nella caduta intera solo le grandezze a riposo); 38 e 54; capi con cordoni o cuciture aperte in una caduta intera (`corpetto-manica`, `abito`); la caduta a 20 × 2; `scripts/checks/bench.mjs` per intero.

**Presunto:** che lo scarto residuo venga dal fast-math di Metal (come in T13: non isolato).

**Trovato per strada, non toccato:** `cargo test --workspace` è rosso per un proptest del mesher (`tests/mesh.rs`, `any_closed_line_is_meshed_or_refused`: "triangle 0 is flipped or flat on the table"), su un seme nuovo che proptest ha scritto in `crates/mou-sim/tests/mesh.proptest-regressions` (non committato): `cc 8c18bd22…` → `points = [(5, 1), (27, 3), (0, 1), (0, 2), (0, 3), (0, 4), (0, 5), (38, 4)]`, `counts` tutti 1, `scale = 10,5466`, `step = 10`. `mesh.rs` non è stato toccato da T16; il resto della suite è verde (175 binari).

## Da T17 (interrotto) — solver nel frame, sonno, risveglio, campo della pelle (2026-11-28; `6e1da24`, `a615c35`, `845d9ce`, `2871ef3`, `1d4dae0`, `8cde4ac`, `13d430e`, `dd3d3f1`)

**Interrotto su richiesta dell'utente, a un punto pulito.** Tutto il codice di T17 è committato e verde nei comandi girati; nulla di T17 è rimasto modificato fuori dai commit. Manca solo l'ultimo `cargo test --workspace` intero (fermato a metà, come chiesto) e questa nota al posto di una "Da T17" completa.

**Fatto e committato** (misurato su Apple M6, Metal, release, salvo dove detto).
- `BodyScene::skin_revision()`: cresce solo con la pelle, mai con forma o agio.
- `DrapeScene`: campo della pelle (`SdfBuilder`) a fette prima del capo (al più `FIELD_SLICE_MS` = 5 ms dentro la fetta da 6), rifatto solo quando cambia la pelle; posa con `place_piece_on` su quel campo; `field()` / `field_revision()` solo a `Ready`, sempre della stessa pelle del capo; la revisione cresce anche con un corpo o un campo nuovi; `set_at_rest(rev)` / `at_rest()`; `build_field(body)` (benchmark). Abito 44 con il campo: 47 fette, la peggiore 4,9 ms.
- `Engine`: `Ready` → `falling` finché `set_drape_at_rest(revision)` → `still` fino alla revisione dopo. **Senza `App` un capo resta `falling`** (stati veri): `drape_protocol.rs` aggiornato, più un test del risveglio.
- `mou-sim/src/gpu/rest.rs` + `shaders/rest.wgsl` (`sim.rest`): velocità massima e vertici non finiti in 16 byte, lettura asincrona, una alla volta; `Watch` = D81 su GPU (lettura ogni 8 passi, 4 quiete di fila dopo la crescita, < 10 mm/s). `ClothState::encode_step` (anello di `MAX_STEPS_PER_FRAME` = 4 blocchi copiati nell'encoder: ogni passo del frame ha le sue uniformi), `encode_rest`, `take_rest`, `rest_ready/pending/submitted`, `StateError::Rest`. Feature `test-util` di `mou-sim`: `COPY_SRC` sulle posizioni solo nei test (D71); è così che i test rileggono le posizioni dell'applicazione.
- `App`: campo caricato prima del capo, mai in un frame che fa passi; il frame che scrive il capo non fa passi; poi `drape_steps_per_frame()` passi (default 1, `set_drape_steps_per_frame` 1–4: decisione dell'utente aperta), crescita e rampa in `DRAPE_GROW_S` = 1,5 s come l'oracolo, `sim.rest` ogni 8 passi, normali solo quando le posizioni cambiano (non più a ogni frame disegnato, scostamento da T09); a riposo zero passate e zero letture; in Linee e con "Addosso" spento né disegno né passi; GPU persa: nessun passo. `headless --falling`.
- Test: `drape_fall.rs` (`gonna-piega` 44 a specchio: `preparing` → `falling` → `still`, a riposo coppia 0,12 mm, pelle vera (BVH) ≥ 1,42 mm, 0 sotto 0,5; a riposo nessuna passata anche orbitando; risveglio con "Rimetti addosso", orlo cambiato, taglia 50, a 4 passi per frame); `gpu_rest.rs`; `app_cloth*.rs` aggiornati; proptest della scena incrementale con il campo, **400 casi verdi** (185 s); `scene/drape_idle` **94 ns** (budget 0,05 ms) registrato in `bench.mjs`.
- Numeri (ignorato `drape_fall -- --ignored`): riposo simulato alla 44 con la posa nuova `gonna-piega` **5,73 s**, `gonna-ruota` **6,80 s**, `abito` **6,80 s**; abito che cade `sim.solve` **1,45 ms**, `main` 0,06 ms, `sim.rest` 0,017 ms, `sim.normals` 0,004 ms, CPU del frame 0,20 ms. Allocazioni: frame fermo 0; frame che cade circa 706 blocchi, tutti dentro wgpu (le stesse chiamate dirette 708): da guardare in T28.
- Chrome (e2e `cloth.spec.ts`, motore vero, "Abito"): `off → preparing → falling → still` in 6,1 s, 47 frame di preparazione, 322 di caduta (circa 5,4 s simulati contro 6,80 nativi: **non spiegato**, presunta numerica diversa di Dawn); tutti gli shader compilati senza modifiche, nessun errore né avviso WebGPU/WGSL. `check.mjs --only=typegen,wasm,web,e2e` verde (88 e2e).

**A metà:** niente nel codice. Il `cargo test --workspace` finale è stato fermato; prima erano verdi per intero `mou-core` (release) e `mou-sim --features gpu`, tranne `mesh_no_alloc` e `sew.rs::a_ring_of_panels_is_sewn_all_round`, che dipendono dalle modifiche al mesher non committate di un altro autore (`mesh.rs`, `mesh_no_alloc.rs`, `sew.rs`, non toccate da T17).

**Manca rispetto al compito:** questa nota completa (scostamenti già elencati qui sopra); `cargo test --workspace` girato fino in fondo dopo l'ultimo commit.

**Aperto per T18/T19:** un capo che esplode (velocità non finite) si ferma e si dice `still` (nessun motivo nel protocollo per dirlo); nessun limite di tempo: un capo che non si ferma mai resta a simulare; con un nuovo posa che sta in un frame "Rimetti addosso" passa da `still` a `falling` senza `preparing` visibile. T19 può riusare la rilettura di `drape_fall.rs` per i golden di caduta.

**Ordine per riprendere:** (1) `cargo test --workspace` quando il mesher dell'altro autore è committato; (2) se verde, T17 è chiuso.

## Mesher: due casi di proptest (2026-11-28; `0429deb`, `2b5f1e8`)

**Caso 1, `any_closed_line_is_meshed_or_refused` (seme `8c18bd22…`).** Causa: l'ultimo lato va da (38, 4) a (5, 1) passando sopra il primo, che arriva a (27, 3): sugli interi i tre punti sono allineati, scalati per 10,5466 il vertice 1 dista 2,6·10⁻¹⁵ mm dal lato. I predicati esatti vedono solo una punta sottilissima, non un errore: il triangolo 0-1-7 è antiorario esattamente (`orient2d` = −9·10⁻¹³) e piatto in qualunque arrotondamento (il test lo calcola in f64: 0). Correzione: dopo la rifinitura ogni triangolo del pezzo più basso di `FLAT_MM` = 1 µm (due volte l'area sul lato più lungo, senza radici) rifiuta con `MeshError::Crossing`: il bordo che si tocca. L'asserzione del test è invariata. Triangolo più basso misurato: 5,36 mm nei golden, 0,04 mm nei test di `tests/mesh.rs`.

**Caso 2, `a_smooth_outline_is_meshed_well` (seme `01992162…`).** Causa: un tratto di un solo punto del contorno (0,58 mm, un segmento) fra tratti contati a 8–15 mm; il bordo non si spezza mai, quindi i triangoli lì non possono essere buoni (1,01% degli angoli sotto 20°, minimo 5,2°). Deciso con i numeri, è il generatore a uscire dal dominio: su 20.000 contorni lisci la quota sotto 20° resta ≤ 0,65% dove ogni rapporto fra segmenti vicini è ≥ 0,1 e supera l'1% sotto 0,08; nei golden il rapporto minimo è 0,68 (segmento più corto 0,88 passi). `MIN_SEGMENT_RATIO` = 0,1 e `MeshError::Uneven` nel prodotto; il dominio è scritto nei documenti di `mesh_piece` e del modulo e nei test. I proptest accettano il rifiuto solo se il bordo ricampionato dal test è davvero sotto il rapporto (1%, 5% con una pince); `a_ring_of_panels_is_sewn_all_round` ora arriccia al più 3:1 (prima fino a 13:1); `mesh_no_alloc` tiene il lato in un segmento con lati da 33 mm accanto.

**Verificato:** golden (`sim_mesh_golden`, `sim_pack_golden`, `drape_scene`) agli stessi byte (impronta FNV di ogni maglia, 181 chiamate, prima e dopo) e verdi, anche `app_cloth`; proptest del mesher a 2.000 casi verdi, e a 20.000 i quattro proptest di `tests/mesh.rs`; `sew` a 2.000; `sim/mesh_piece_5k` 2,11 ms (budget 10); zero allocazioni al secondo giro; clippy e wasm32 verdi.

**Resta:** sopra il rapporto un tratto molto più corto dei vicini costa ancora qualche angolo sotto 20° (fino a 5,9°), dentro l'1%. Nel prodotto un lato arricciato fino a 6× contro un tratto contato a un segmento può scendere sotto 0,1 per l'arrotondamento dei conteggi e ora è rifiutato (`drape.rs` lo riporta come `NotSewn`): non misurato su capi veri, presunto raro. Il seme `eb2900a4…` (lato di 10 mm contro 300) è di questo lavoro: un rifiuto `Uneven` prima che il test lo accettasse.

## Da T16b — misura dei sotto-passi (2026-12-03; `07c5242`, `5587da9`, `5104543`, `ef0c4b7`, `c220e02`)

**Esito della regola d'arresto (D86): resta 30, D86 confermata.** Nativo `sim.solve` a 30 × 1: 95° percentile 1,49–1,98 ms, massimo 4,8–6,5 ms (≤ 8). Chrome: il 100% dei frame ≤ 17,5 ms, headless e con finestra. Nessuna costante del prodotto cambiata; (B) misurato solo per confronto.

**Cosa si misura.** L'abito del golden `abito` con il suo corpo (taglia 44, agio 5 mm), Tela, nel frame dell'app: campo della pelle, cuciture, `sim.rest` ogni 8 passi, normali, disegno. Dalla posa al riposo D81. Apple M6, macchina scarica (load 1,6–1,8), nessun altro lavoro in parallelo.
- Nativo: `cargo run -p mou-core --release --example headless -- --until-still [--substeps N --link-passes N --steps-per-frame N]`. Metal, release, 1280×720, overlay acceso, GPU attesa dopo ogni frame (come un vsync; il tempo reale nativo quindi non è a 60 Hz e non si riporta). Statistiche sulle letture GPU distinte (serial nuovo) dei frame che fanno passi; `sim.solve` sommato sui passi del frame; "frame GPU" = somma di tutte le passate del frame.
- Chrome: `cd apps/web && npm run measure:fall` (headless) e `MOU_E2E_HEADED=1 npm run measure:fall` (finestra). Spec `e2e/fallMeasure.spec.ts`, saltato nella suite normale. Il documento entra con `loadDocument` (corpo 44, verificato `avatar.size` = 44). Tempo di frame = intervallo tra i timestamp di `requestAnimationFrame` consecutivi (non il tempo JS), sui frame dal primo passo al riposo. `sim.solve` dalle timestamp query del browser (`timestamp-query` presente; Chrome quantizza i tempi).
- **Adattatore di Chrome: la GPU vera.** Chrome 158 (`HeadlessChrome/158` in headless), `navigator.gpu.requestAdapter()`: vendor `apple`, architettura `metal-3`, `isFallbackAdapter` falso. Nessuno SwiftShader. Il nome dell'adattatore non è esposto dal browser (`system.adapterName` vuoto).
- **Headless non segue il vsync:** i rAF arrivano a 60 Hz fissi (16,665–16,67 ms, il massimo non si muove mai), quindi il ritardo della GPU non vi si vede. La misura valida per il ritmo dei frame è quella **con finestra**: lì lo schermo va a **120 Hz** (ProMotion), e il limite di 17,5 ms vale comunque.

**Numeri** (ms; nativo: 3 esecuzioni per configurazione, Chrome: 2; intervalli = da esecuzione a esecuzione). Il massimo nativo è sempre il **primo** passo (cache e frequenze a freddo: `maxAt` = 0).

| Config | Ambiente | `sim.solve` mediana / 95° / max | Frame GPU mediana / 95° / max | Tempo di frame (rAF) mediana / 95° / max, frame | Riposo: passi, s simulati, s reali |
| --- | --- | --- | --- | --- | --- |
| **A** 30 × 1 | nativo | **1,48 / 1,49–1,98 / 4,8–6,5** | 1,55 / 1,57–2,04 / 5,0–6,7 | — | 408, **6,80**, — |
| | Chrome headless | 5,24–5,37 / 5,70–5,77 / 6,8–8,3 | 5,57–5,70 / 5,96–6,10 / 7,1–8,5 | 16,67 / 16,67 / 16,67, 408 (0 > 17,5) | 408, 6,80, 6,80 |
| | Chrome finestra (120 Hz) | 3,67–4,19 / 5,11 / 5,4–6,4 | 4,19–4,46 / 5,31–5,37 / 5,7–6,6 | **8,33 / 9,82–9,88 / 10,3**, 408 (0 > 17,5) | 408, 6,80, **3,40** |
| **B** 20 × 2 | nativo | 1,06 / 1,06 / 3,6 | 1,12 / 1,15 / 3,8–3,9 | — | 472, 7,87, — |
| | Chrome headless | 3,80–3,87 / 4,13 / 4,5–5,4 | 4,06–4,13 / 4,39 / 4,9–5,8 | 16,67 / 16,67 / 16,67, 472 | 472, 7,87, 7,87 |
| | Chrome finestra | 3,34–3,47 / 4,85–4,98 / 5,1–5,6 | 3,87–4,19 / 5,24–5,31 / 5,7–5,8 | 8,33 / 9,81–9,85 / 10,3, 472 | 472, 7,87, 3,93 |
| **A, 2 passi a frame** | nativo | 2,96 / 3,46–3,47 / 9,3–10,3 | 3,03 / 3,52–3,55 / 9,4–10,4 | — | 408, 6,80, (204 frame) |
| | Chrome headless | 6,23–8,06 / 6,69–8,59 / 9,2–9,3 | 6,36–8,26 / 6,82–8,78 / 9,5 | 16,67 / 16,67 / 16,67, 204 | 408, 6,80, 3,40 |
| | Chrome finestra | 4,03–4,52 / 4,85–5,37 / 5,6–9,6 | 4,19–4,65 / 4,98–5,57 / 5,8–9,8 | 8,33 / 9,91–10,33 / 10,3, 204 | 408, 6,80, 1,70 |

- Con 2 passi `sim.solve` è per frame (due passate sommate). Il massimo nativo di 9,3–10,3 ms è il primo frame, freddo: il 95° è 3,5 ms.
- Nessun frame senza passo in nessuna corsa di Chrome (passi = frame di caduta × passi a frame): il browser non salta passi.
- In Chrome con finestra il 13–15% dei frame non ha una lettura GPU (anello di 3 a 120 Hz): 344–418 letture su 408–472.
- (B) arriva a riposo **più tardi** di (A): 7,87 contro 6,80 s simulati.
- **Chrome costa 2,5–3,5 volte il nativo** per lo stesso passo (5,3 headless, 3,7–4,2 con finestra, contro 1,48 ms). Non indagato: presunti i controlli di robustezza di Dawn sugli accessi agli storage buffer e le frequenze della GPU (in headless la GPU lavora 5 ms ogni 16,7 e resta più bassa). Resta sotto 8 ms anche nel browser, a 1 passo.

**La caduta in Chrome di T17 (5,4 s contro 6,80): spiegata.** `cloth.spec.ts` apre `?esempio=abito`, e un esempio va sul corpo che c'è (`OpenExample` tiene l'avatar): quello di un progetto nuovo, la **taglia 42**. Il nativo carica il golden con il suo corpo, la 44. Alla 44 Chrome si ferma a **408 passi, 6,80 s, lo stesso passo del nativo**; alla 42 (prima prova di questo task, stesso spec con `?esempio=abito`) a 320 passi, 5,33 s, come i 322 frame di T17. Esclusi: passi saltati (0), sotto-passi diversi (impostati e letti dal core), soglia del riposo diversa (stesso codice, stessa lettura). Il resto dello scarto 42/44 non è indagato: è un altro capo su un altro corpo.

**Da sapere per T18 / T19 e per la decisione aperta sui passi a frame.**
- **La caduta va al ritmo dello schermo, non del tempo:** un passo da 1/60 s per `requestAnimationFrame`. Su uno schermo a 120 Hz l'abito cade già al doppio del tempo reale (3,4 s invece di 6,8), con 2 passi a frame al quadruplo (1,7 s); su uno schermo a 60 Hz (o un browser che rallenta i rAF) al tempo vero. Il "5 s a riposo" del PLAN in tempo reale dipende quindi dallo schermo. Decisione dell'utente (passi a frame), non toccata.
- A 2 passi a frame: nativo 95° 3,5 ms, Chrome con finestra 95° 4,9–5,4 ms di `sim.solve` e frame entro 10,3 ms; Chrome headless fino a 8,6 ms di `sim.solve` al 95°, frame sempre a 16,67. Regge in entrambi gli ambienti su questa macchina; su una GPU integrata più lenta non misurato.
- Per confronti Chrome ↔ nativo usare `loadDocument` del golden, non `?esempio=` (corpo 42). `cloth.spec.ts` non è stato cambiato.
- `gpu/sim_abito_fall` (budget 8 ms, sul 95° di `sim.solve`, 30 × 1) è registrato in `budgets.json` e `bench.mjs` (passo 3e); la baseline non è stata aggiornata.

**Strumenti e scostamenti.**
- `App::set_drape_passes(substeps, link_passes)` / `drape_passes()`: parametri di sola misura, documentati come tali; il prodotto non li chiama, nessun comando della UI li raggiunge. `App::pass_timings_serial()` (da `GpuTimers::latest_serial()`) per riconoscere una lettura nuova; `mou_core::SOLVE_PASS`.
- Bridge WASM: `MouApp.measureDrape`, `setGpuTiming`, `fallSample(out: Float64Array)` (nessuna allocazione in Rust); metodi `wasm_bindgen`, **fuori dal protocollo tipizzato** dei `Command`: li raggiunge solo l'hook `__mouE2E.measure` con `?e2e=1`.
- Il budget è controllato sul 95° percentile, non sulla mediana né sul massimo (il massimo è il primo passo a freddo e si riporta soltanto).
- Il passo 3e di `bench.mjs` **non è stato eseguito** dentro il bench completo (17 min, rimandato al coordinamento): verificato solo l'esempio con `--out` e i campi che il passo legge.

**Non misurato:** GPU integrate diverse da Apple M6, Windows/Linux, altri browser; Chrome a 60 Hz con finestra (lo schermo di questa macchina è a 120 Hz); taglie diverse dalla 44 nel nativo (la 42 solo in Chrome, solo il riposo); le regole 5–7 a 20 × 2 (non servivano: la regola d'arresto si ferma ad A).

## Da T17b — tempo vero, capo che esplode, limite della caduta (2026-12-03; D94)

**Fatto.** (a) `App` fa i passi che il tempo chiede (`Pace` in `app.rs`): velocità `DRAPE_SPEED` = 1, aggancio entro `SNAP_MS` = 1 ms, pausa oltre `PAUSE_MS` = 250 ms, al più 4 passi e 4 passi di debito; `now_ms` non finito o all'indietro: la velocità arrotondata. Un frame senza passi non registra nulla (né normali né `sim.rest`). `set_drape_steps_per_frame` non c'è più: `set_drape_speed` ovunque, `headless --speed X` al posto di `--steps-per-frame N` (a 60 Hz identici), campo `speed` nel JSON di `--until-still`, `measureDrape(substeps, linkPasses, speed)`. (b) `DrapeUnavailable::Unstable`, `DrapeScene::set_unstable` / `unstable`, `Engine::set_drape_unstable`; `Redrape` accettato in quello stato; UI: frase, "Rimetti addosso" visibile (`canRedrape`), client finto. (c) `DRAPE_MAX_FALL_S` = 20 s dopo la crescita (passo 1.290), `set_drape_max_fall_s` per i test, `cloth_given_up()`.

**Test.** Unitari di `Pace` (60 Hz con jitter 16,0–17,5 ms sempre 1, 120 Hz uno ogni due, 30 Hz due, velocità 2 e 0,5, pausa di 30 s, singhiozzo di 200 ms, orologio rotto o all'indietro, tempo dimenticato) e di `fall_limit`. `drape_fall.rs`: `the_fall_follows_the_time_not_the_display` (stesse cose sul capo vero, più "Rimetti addosso" con mezzo passo dovuto: `[0, 1, 0, 1]`), `a_garment_that_blows_up_is_unavailable_until_put_on_again` (NaN scritto nelle posizioni sulla GPU → `falling` → `unavailable/unstable`, non disegnato, fermo; "Rimetti addosso" → riposo), `a_garment_that_does_not_come_to_rest_is_given_up` (limite a 0,5 s: fermo al passo 120). `drape_protocol.rs`: il motivo nuovo nel motore da solo. Vitest: frase, bottone, client finto. L'e2e `cloth.spec.ts` copre già `cade` → `fermo` col motore vero: nulla aggiunto.

**Numeri invariati:** a 60 Hz (test, `headless`, Chrome headless) un passo per frame come prima: i 408 passi dell'abito 44 non cambiano. Con finestra a 120 Hz l'abito ora cade in 6,80 s veri, non 3,40 (non rimisurato in Chrome).

**Non verificato:** Chrome con finestra a 120 Hz dopo il cambio (`npm run measure:fall` non rilanciato); `bench.mjs` non rilanciato (il bench `drape` passa a `set_drape_speed(4.0)`, stessa sequenza a 60 Hz). Un capo che esplode davvero non è stato visto: il test lo simula scrivendo NaN.

**Aperto (non toccato).** Con "Addosso" non disponibile l'interruttore appare spento ma il motore lo tiene acceso: toccarlo manda `setWorn on`, che non fa nulla (vale per tutti i motivi, non solo `unstable`). Per `unstable` la via d'uscita è "Rimetti addosso" o una linea spostata.

**Per T19 (golden di caduta su `gonna-piega` e `corpetto-piega`).** Usare `drape_fall.rs` come base: `Clock` a 60 Hz (un passo per frame, deterministico) o `frame(f64::NAN)`; `set_drape_speed(4.0)` per un test quattro volte più corto con lo stesso riposo al passo; `cloth_steps()` dà il passo del riposo; `positions(app)` rilegge le posizioni (feature `test-util`). Un golden deve fallire anche su `unavailable/unstable` e su un capo fermato dal limite: `App::cloth_given_up()` dice se lo `still` è un riposo vero (D81) o il limite di D94c.

## Da T19 — chiusura della tappa B (2026-12-03; `1e5a057`, `2b5ba95`, `7b1db84`)

**In breve.** Golden di caduta in `crates/mou-core/tests/drape_golden.rs`: `gonna-piega` e `corpetto-piega` a specchio, 38, 44 e 54, nel prodotto (`App`, solver nel frame, 30 sotto-passi, cuciture una volta, Tela), a `set_drape_speed(4.0)` (stesso passo di riposo). **Cinque casi su sei passano; `corpetto-piega` 54 no** (`#[ignore]` con il numero, soglie non toccate). Il golden fa parte di `cargo test --workspace` (passo `test` di `check.mjs`, `MOU_REQUIRE_GPU=1`): **6,3 s in debug, 2,7 s in release** per i sei casi con due cadute ciascuno. L'aiuto dei test di caduta (app, orologio a 60 Hz, pelle vera, rilettura delle posizioni) è passato in `tests/common/drape_app.rs`, usato anche da `drape_fall.rs` (che passa uguale).

**Cosa afferma ogni caso** (soglie: coppia ≤ 1 mm, media ≤ 0,2 mm, pelle vera ≥ 0,5 mm con 0 vertici sotto, ordito di ogni pezzo ≤ +2% (regola 6 di D82), tutto finito, `still` e non `unavailable`, non rinunciato (D94c), stessi byte su due cadute; vita della gonna come D82 / D84: bordo ≤ carta + 13 mm + 1%, quota media entro 15 mm dalla partenza). Il giro vita è il giro `High` di `drape.loops()`.

| Capo | Taglia | Coppia peggiore, mm | Media, mm | Minimo dalla pelle, mm | Ordito | Riposo, passo (s simulati) | Vita: bordo / carta, mm | Quota vita, mm | Esito |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `gonna-piega` | 38 | 0,154 | 0,006 | 1,589 | +0,28% | 384 (6,40) | 610,7 / 600,4 (+10,4) | −0,3 | passa |
| | 44 | 0,119 | 0,005 | 1,417 | +0,42% | 344 (5,73) | 730,3 / 720,7 (+9,6) | −0,1 | passa |
| | 54 | 0,223 | 0,006 | 0,733 | +0,44% | 376 (6,27) | 950,1 / 941,5 (+8,6) | −0,1 | passa |
| `corpetto-piega` | 38 | 0,129 | 0,011 | 1,405 | +0,28% | 184 (3,07) | — | — | passa |
| | 44 | 0,171 | 0,011 | 1,287 | −0,06% | 128 (2,13) | — | — | passa |
| | 54 | 0,223 | 0,011 | 1,530 | −0,02% | **non arriva** (1.290, limite) | — | — | **FALLISCE** |

- **`corpetto-piega` 54 non si ferma.** Al limite di 20 s dopo la crescita (D94c, 1.290 passi) il vertice più veloce va a **390,3 mm/s** (D81: sotto 10). Stesso numero a velocità 2 e 4 (determinismo); a velocità 1 il limite cade oltre la rinuncia del test (1.200 frame). Il resto è a posto (coppia 0,223 mm, pelle 1,530 mm, ordito −0,02%): è una vibrazione, non un capo caduto male. Non diagnosticato: decide l'architetto. Per riprodurlo: `cargo test -p mou-core --release --test drape_golden -- --ignored --nocapture` (la riga di `tracing::warn` con la velocità esce su stderr).
- **I due casi che si guardavano passano.** La 54 della gonna arriva a riposo vero (D81, 30 frame fermi) a 6,27 s, non solo per velocità finale; la 38 nel solco dei glutei (sull'SDF) a 6,40 s, pelle a 1,59 mm. Nessuno dei due ha niente di diverso dalle altre taglie.
- I **5 s di riposo del PLAN** restano non rispettati dalla gonna (5,73–6,40 s): già noto (T20a, T17).
- La minima distanza della 54 della gonna (0,733 mm) è il più vicino alla pelle di tutti i casi: margine 0,23 mm sui 0,5 mm; è il galleggiamento del campo a 6 mm (D91), da guardare quando entrano capi con seno e ascelle alla 54 (T29).

**"Addosso" non disponibile.** `isSwitchedOn` (`apps/web/src/ui/wornLogic.ts`): l'interruttore è acceso per ogni stato diverso da `off`, quindi con `unavailable` appare acceso con la frase accanto e un tocco manda `setWorn off`. `isWorn` resta com'è (testo di stato, "Rimetti addosso"). Vitest nuovi: l'insieme degli stati, un tocco da ogni motivo non disponibile spegne e dimentica; due test aggiornati (`aria-checked="true"`). E2e: nessuna attesa cambiata.

**Non verificato.** Altre macchine e altri adattatori (i byte uguali valgono sulla stessa macchina); Chrome con il capo vero a 38 e 54; il golden non guarda il bordo del corpetto (scollo) né i giri non alti; la vita è letta sul giro `High`, non sulla fettuccia sulla GPU.

## Da T25 — resa del capo (2026-12-03; `0bdfe08`, `c5c9eee`, `cd9accb`)

**Causa delle chiazze, misurata.** Con "Addosso" il corpo disegnato era la superficie di lavoro (forma più agio), il capo collide con la pelle e ci galleggia a 1,3–1,5 mm. Alla 44, forma accesa, agio 5 mm, a riposo: il capo sta fino a **24,5 mm dentro la superficie disegnata** (`abito` 1.529 vertici su 5.401 dentro, `gonna-ruota` 890 su 4.025: la forma fa da ponte tra le cosce; 6,4–8,8 mm e metà dei vertici su `gonna-piega` e i corpetti). Non è precisione della profondità (Depth32Float a profondità inversa). Nel test dei pixel, prima: 1.000–1.450 pixel di corpo nel capo per vista su gonne e abito.

**Cosa cambia.**
- `app.rs`: con il capo dato al renderer si disegna la pelle (`drawn_body(body, worn)`), altrimenti la superficie di lavoro; il corpo si riscrive quando cambia la revisione o questa scelta (`body_drawn: (u32, bool)`). Gancio di test `App::set_body_color` (feature `test-util`).
- Renderer: con un capo disegnato **niente pezzi né linee** (`ClothPass::draw` dice se ha disegnato); il corpo è spinto **6 mm più lontano lungo il raggio dell'occhio** (`BODY_DEPTH_UNDER_CLOTH_MM`, campo `body_depth_mm` di `Globals` nel posto libero dopo `light_dir`: resta 192 byte, i quattro shader cambiano insieme). Serve al capezzolo, che passa il tessuto di 2,7–5,5 mm (più stretto della cella da 6 mm del campo); con 1 mm restavano 1–3 pixel sul seno.
- `cloth.wgsl`: dritto con lucentezza di Charlie e riflesso GGX (F0 0,04) sotto il sole; rovescio = interno del capo, solo ambiente al 70%. `ClothStyle { face, back, sheen, sheen_roughness, gloss, roughness }`, `ClothStyle::TELA` (0,35 / 0,6 / 0,25 / 0,7) è il default; uniforme di 48 byte invariato. **Per T21 / T22:** i preset danno questi quattro numeri e i due colori con `set_cloth_style`; oggi nessuno lo chiama.

**Test dei pixel** (`crates/mou-core/tests/cloth_pixels.rs`): corpo in blu puro, raggio di ogni pixel sulla CPU contro pelle vera e capo a riposo; errore = pixel di corpo dove il raggio trova il capo prima della pelle o entro 10 mm dopo. Cinque golden a specchio alla 44, forma accesa, agio 5 mm, davanti / dietro / fianco: **0 / 0 / 0 per tutti** (circa 0,7 s a capo in release). `every_body` (`#[ignore]`): abito con forma 0 e 1 × agio 0, 5, 20 mm, e `corpetto-manica` e `abito` a 38 e 54: **tutti 0**. `MOU_PIXELS_DUMP=<cartella>` scrive le viste (BMP) con gli errori in rosso.

**Numeri.** `headless` (abito 44 a riposo, 1280×720): `main` 0,041 ms. E2e e schermate in Chrome senza errori; le quattro schermate di `out/prove/M4-b/schermate/` rifatte e guardate: le chiazze non ci sono più.

**Visto, non mio, da guardare (geometra):** sull'abito alla **42** (anche nelle schermate) si vede il rovescio ai fianchi della gonna, dal davanti e dal dietro, e dal fianco una fessura scura dall'anca all'orlo come uno spacco; le coppie cucite sono chiuse (la peggiore 0,26 mm). Alla 44 appena accennato. Prima di T25 c'era uguale, più chiaro (il rovescio prendeva il sole).

**Non verificato.** Altre GPU e Chrome su altri sistemi; i golden alle taglie diverse da 38, 44, 54; capi con le mani appoggiate al tessuto (lì il tessuto copre fino a 6 mm della mano: atteso, non visto).

## Corpetto 54: perché non si ferma (2026-12-03)

**Causa.** Il fondo dei due giromanica della 54 è posato dentro la piega dell'ascella, dove il campo della pelle non lascia posto al tessuto: lungo x il campo tocca al massimo **1,904 mm** (spessore 2) esattamente sul piano di nodi x = ±189, con pendenza in x +0,65 da una parte e −0,57 dall'altra. La pelle vera lì ha il torso a x ≈ 185,2 e il braccio a ≈ 190,7 (5,5 mm di vuoto, distanza vera al massimo 2,97 mm); il campo a 6 mm ne lascia meno di due spessori (lato che galleggia, D91). Un vertice che il tessuto tira su nella piega è sotto lo spessore da tutte e due le parti: la spinta lungo il gradiente della parete più vicina lo porta oltre la cresta, dentro l'altra, di altrettanto, e il sotto-passo dopo lo rimanda indietro. Ogni spinta è uno spostamento del sotto-passo, quindi una velocità (`h / dt`), che la successiva rovescia: **ciclo limite di periodo 2 sotto-passi**, ampiezza 0,2 mm, che non si smorza.

**Chi, dove, da quando** (oracolo CPU con il campo del prodotto, `crates/mou-core/tests/bodice_rest.rs`; la CPU lo riproduce: 396,8 mm/s al passo 1.290 contro 390,3 sulla GPU, quindi è il solver e non il percorso GPU). 14–15 vertici sopra 10 mm/s, tutti al fondo dei due giromanica, a specchio: 994 / 1400 a (±189,0, 1162,15, −22,4) a 363–400 mm/s; 995 / 1401 a (±188,9, 1162,6, −6,8) a 260–287; 996 / 1402 a circa 50; le coppie cucite 877 / 97 e 523 / 1283 a 38–52. Sono vertici di bordo libero dei pezzi 1 e 2 (3 triangoli, 143,6 mm²), senza cordone, non cuciti. Dal frame 3 (0,05 s), costante per 21,5 s. In posa stanno a campo 0,437–0,50, a 2,1–2,4 mm da dove finiscono. 38 e 44 si fermano (frame 172 e 136 sulla CPU): la loro ascella lascia posto.

**Passata per passata** (mm/s lungo lo spostamento netto del sotto-passo; tra parentesi la taglia della passata), media sugli ultimi 60 frame:

| Vertice | predict | strain | bend | links | bands | collide |
| --- | --- | --- | --- | --- | --- | --- |
| 1400 | −364,5 (364,5) | +186,9 (1010,2) | +0,8 (7,4) | 0 | 0 | +541,4 (1110,7) |
| 994 | −330,6 (397,4) | +127,2 (1059,7) | +0,9 (7,0) | 0 | 0 | +599,9 (1175,3) |

Sul 994, negli ultimi quattro sotto-passi: `strain` tira il vertice 0,46–0,72 mm a sotto-passo dentro l'ascella; `collide` lo spinge 0,47–0,84 mm, un sotto-passo lungo (+0,70, −0,69, −0,20) (campo 1,53–1,57) e il successivo lungo (−0,77, −0,61, −0,18) (campo 1,19–1,23): le due normali fanno **n₁·n₂ ≈ −0,08**, un angolo retto. Cuciture e cordoni non c'entrano.

**Caso minimo** (`crates/mou-sim/tests/cpu_crease.rs`): un vertice tirato da un legame morbido dentro una piega di due piani ad angolo retto. Con una passata della pelle: **197,0 mm/s** a 1 s e a 5 s, sotto lo spessore; con due: **0,00006 mm/s**, fermo sulla punta del posto che le due pareti lasciano.

**Rimedio: la passata della pelle due volte a sotto-passo** (`cpu::SKIN_PASSES = 2`; sulla GPU un dispatch in più dello stesso `collide.wgsl`, che non cambia di una riga, come le cuciture risolte due volte di D85). È la passata in più che il compito ammetteva; `DRAPE_SUBSTEPS`, `DRAPE_LINK_PASSES`, D81 e le soglie dei golden sono quelli di prima. Sono due passi delle proiezioni alternate su due semispazi (von Neumann 1950; Bregman 1965): la seconda passata trova il vertice dove l'ha lasciato la prima, contro l'altra parete, e lo toglie anche da quella con il suo attrito. Con pareti ad angolo retto o più chiuse (n₁·n₂ ≤ 0) il vertice finisce ogni sotto-passo dalla stessa parte, spinto per ultimo dalla stessa parete: spostamento netto zero, velocità zero. Proptest: piega da 90° a 20°, tiro fino a 1 mm a sotto-passo inclinato fino a ±60°, sempre a riposo (D81) in 2 s.

**Due forme scartate prima di questa**, tutte e due "la pelle chiesta due volte dentro lo stesso dispatch" (nessuna passata in più):
- attrito a ogni giro: ferma il corpetto e passa le regole 5–7, ma il test della passata da sola (`gpu_collide::the_pass_alone_follows_the_cpu`) va a 1,26·10⁻⁴ mm contro `PASS_TOL_MM` 5·10⁻⁵ con attrito 5 (l'attrito del secondo giro moltiplica l'arrotondamento del primo). La soglia non è stata toccata;
- secondo giro di sola spinta, senza attrito: parità a posto e i sei golden passano, ma la `gonna-ruota` 54 dopo il riposo di D81 (6,23 s) continua a muoversi (54,7 mm/s a 8 s, poi 8,7 7,5 3,0 9,7) e la sonda della regola 5 la legge fallita.
Con due dispatch la passata resta quella di prima (parità della passata da sola 7,6·10⁻⁶ mm a ogni attrito) e la gonna a ruota decade pulita.

**Dopo il rimedio**, nel prodotto (`drape_golden`, sei casi su sei, `#[ignore]` tolto dalla 54; nessun byte atteso cambiato: `cpu_bands` tiene le impronte di prima di T13a con una passata sola, scritta a mano nel test):

| Capo | Taglia | Coppia peggiore, mm | Media, mm | Minimo dalla pelle, mm | Ordito | Riposo, passo (s simulati) | Vita: bordo / carta, mm | Quota vita, mm |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `gonna-piega` | 38 | 0,280 | 0,006 | 1,583 | +0,29% | 384 (6,40) | 610,8 / 600,4 (+10,4) | −0,2 |
| | 44 | 0,175 | 0,007 | 1,425 | +0,42% | 344 (5,73) | 730,3 / 720,7 (+9,7) | −0,2 |
| | 54 | 0,081 | 0,004 | 0,743 | +0,44% | 376 (6,27) | 950,1 / 941,5 (+8,6) | −0,1 |
| `corpetto-piega` | 38 | 0,124 | 0,012 | 1,407 | +0,27% | 120 (2,00) | — | — |
| | 44 | 0,171 | 0,010 | 1,292 | −0,07% | 128 (2,13) | — | — |
| | 54 | 0,217 | 0,010 | 1,489 | −0,10% | **120 (2,00)** | — | — |

- **Regole 5, 6, 7** (`sim_probe`, CPU, 30 sotto-passi): `waist_of_the_wheel_skirt_with_the_tape` 38, 44, 54 passano (riposo 7,47 / 6,53 / 7,70 s; bordo +10,5 / +9,6 / +8,1 mm; la 38 sul BVH prima non arrivava a riposo, D88); `warp_of_the_dress` passa (+1,56%, riposo 7,12 s); `sleeve_with_the_tape` passa (riposo 3,88 s, coppia 0,28 mm). `rest_on_the_distance_field` sul campo del prodotto (`SdfHalf`, 30 sotto-passi): ruota 38 / 44 / 54 a riposo a 5,63 / 6,78 / 6,63 s, abito 44 a 6,87 s (+1,47%), manica 44 a 3,83 s (pelle vera a +0,84 mm, come prima); nessuna riga peggiora rispetto al solver di prima e dodici che non arrivavano a riposo (BVH e `SdfPlane`) ora ci arrivano, dieci passando la regola. Restano fallite, come prima: abito a 20 sotto-passi (ordito), abito su `SdfPlane` a 30 e ruota 44 su `SdfPlane` a 20 (non a riposo).
- `drape_fall` (compresa la misura ignorata) e `gpu_drape_fall --ignored` passano: GPU − CPU coppia −0,009 / −0,002 mm, pelle +0,000 / +0,001 mm.
- **Parità GPU = CPU** a tolleranze invariate; test nuovo `gpu_collide::a_sheet_in_a_crease_narrower_than_the_cloth_follows_the_cpu` (due cilindri che si toccano su un piano di nodi, 82 vertici che la prima spinta porta contro l'altra parete): 3,1·10⁻⁵ mm dopo 10 sotto-passi.
- **Costo** (Apple M6, Metal, release): un dispatch in più a sotto-passo (reticolo: 17 invece di 16). `sim.solve` reticolo da 50 mila vertici: 3,22 ms a 15 sotto-passi (prima 3,19), 6,46 ms a 30 (prima 6,29); abito 44 che cade nel frame: mediana 1,53 ms, 95° percentile 1,71 (prima 1,45–1,48 e 1,49–1,98). Budget 8 ms. `worstVsCpu` 3,7·10⁻⁴ a 15 sotto-passi, 7,3·10⁻⁴ a 30 (prima 6,1·10⁻⁴).

**Cosa il rimedio non fa** (misura `creases_and_pulls` di `cpu_crease.rs`):
- **Piega più aperta di un angolo retto** (n₁·n₂ > 0) con il tiro entro pochi gradi dalla bisettrice: le pareti si alternano ancora (pareti a 130°, tiro 0,5 mm a sotto-passo: 16,9 mm/s con due passate contro 31,3 con una; con il tiro a 10° dalla bisettrice 0). La soluzione esatta `λ₁n₁ + λ₂n₂` dalle due profondità la chiuderebbe, ma deve distinguere una seconda parete dalla stessa parete letta un po' girata: una soglia d'angolo che oggi non c'è.
- **Piega più chiusa di un angolo retto**: il vertice si ferma, ma sotto lo spessore (pareti a 30°, stesso tiro: a campo 1,63 mm invece di 2); non sotto la pelle.
- **Il numero di passate deve restare pari**: con tre l'ultima spinta è dell'altra parete e il corpetto 54 vibra a 37,9 mm/s.
- La causa a monte resta: la posa mette il fondo del giromanica dentro l'ascella e il campo a 6 mm lì non lascia posto (D91). Non toccate né la posa né il campo.

**Non spiegato, non verificato.** Perché la seconda spinta senza attrito lasci la gonna a ruota 54 a muoversi dopo il riposo (86 vertici di una piega appesa, a 19–22 mm dalla pelle: non sono loro in contatto) non è stato cercato. Chrome e altri adattatori non provati; taglie diverse da 38, 44, 54 non provate; `cargo test --workspace` intero e il bench completo non rilanciati (come da compito). La decisione non è scritta in `docs/DECISIONS.md`: il numero lo dà chi coordina.

## Da T19b (D96, il cuneo dell'ascella a 46 e 52; 2026-12-03)

**Esito: D96 ritirata.** I criteri 1, 2, 4, 5 e 6 passano con la regola, il 3 no: una riga di `rest_on_the_distance_field` peggiora (sotto). Per la regola d'arresto del compito il codice della regola è tolto da `main`; resta, intero e con i suoi test, sul ramo locale `m4-t19b-wedge` (commit `efbe4dc`, sopra `a698a8a`), da riprendere se chi coordina decide diversamente. In `main` entra il controllo delle nove taglie (`drape_golden.rs`) con il limite di D94c (1.290 passi) a 46 e 52 e 300 alle altre, la sonda del passo 0 (`bodice_rest.rs`, `the_wedge_at_52_and_46`) e la misura del caso minimo (`cpu_crease.rs`, `the_most_open_crease_that_does_not_rest`). M2 della revisione resta limite dichiarato.

**Passo 0: sono due pareti, a tutte e due le taglie.**
- L'oracolo CPU (campo del prodotto, 30 sotto-passi, `bodice_rest.rs`) riproduce la coda: riposo (D81) alla 52 al frame 1.133 (18,9 s), alla 46 al 387 (6,45 s), contro 120–149 alle altre sette (38: 143, 40: 149, 42: 132, 44: 135, 48: 120, 50: 148, 54: 130). La GPU su questa macchina dà gli stessi passi della revisione: 120, 152, 128, 128, **536**, 120, 120, **1.000**, 120.
- **52**, frame 300, i due vertici più veloci (1354 e 975, a specchio, in (∓182,9, 1162,8, −21,1), 47,1 e 21,9 mm/s): spingono **tutte e due le passate a ogni sotto-passo**. Prima passata: profondità 0,29–0,32 mm, n₁ = (∓0,47, −0,86, −0,19), a inizio sotto-passo fuori (stima `h + disp·n` −0,07; letta +0,02–0,03). Seconda: 0,07–0,085 mm; due sotto-passi su tre la stessa parete (n₁·n₂ = 0,999), uno su tre l'altra, n₂ = (±0,67, −0,72, −0,17): **n₁·n₂ = +0,34** (piega di 110°), stima a inizio sotto-passo +0,002…+0,016 mm (letta +0,018…+0,029). Ciclo di periodo 3 sotto-passi.
- **46**, frame 200 (a 300 è già fermo): vertici 800 e 1145 in (±159,1, 1177,7, 6,9), 67,5 e 21,3 mm/s, non il fondo del giromanica della 52. Spingono tutte e due le passate a ogni sotto-passo: prima 0,13–0,18 mm, n₁ = (∓0,67, −0,72, +0,20); seconda 0,055–0,076 mm, la stessa parete quattro sotto-passi su cinque, l'altra uno su cinque, n₂ = (±0,91, −0,40, +0,11): **n₁·n₂ = −0,30** (piega di 72°, più chiusa di un angolo retto), stima a inizio sotto-passo ≤ +0,045 (letta ≤ +0,054). Periodo 5. Quindi sul campo del corpo anche una piega più chiusa di un angolo retto vibra con due passate: quello che D95 e il commento di `cpu::collide` dicono fermo (n₁·n₂ ≤ 0) vale sul caso minimo a piani, non sul campo trilineare.
- **Caso minimo** (`cpu_crease.rs`, due passate, tiro fino a 1 mm a sotto-passo e ±60°, quattro partenze, 2 s): sopra la velocità di D81 da 112° a **134,5°** (n₁·n₂ da 0,37 a **0,70**; 11,6 mm/s a 134,5°, il tiro sempre dritto lungo la bisettrice, al più 66 mm/s a 126°); a 136° 2,5 mm/s, da 136,5° a 176° e da 110° in giù 0,001. Con passo di un quarto di grado, un grado di inclinazione e 0,05 mm di tiro il limite non si sposta. A 178° 10,2 mm/s con il tiro a 60°: è uno scivolamento su un piano quasi liscio, non due pareti, fuori dall'intervallo del compito. **`WEDGE_COS` = 0,9** (piega di 154°, 20° di margine), fissato qui e mai sul capo.
- Nessuna delle tre condizioni d'arresto: spingono due passate, n₁·n₂ (0,34 e −0,30) è sotto 0,9, il vertice parte entro `WEDGE_SLACK_MM` (0,1 mm). Regola scritta.

**La regola, come scritta** (ramo `m4-t19b-wedge`). In `cpu::collide` e `collide.wgsl`, stesso shader per i due dispatch: la spinta che trova `disp.w = 0` e il vertice fuori a inizio sotto-passo (`h + disp·n ≤ 0,1`) lascia `disp.w = 1` e la sua normale in `vel` (morto tra `predict` e `velocity` su CPU e GPU: lo leggono solo `predict`, `velocity` che lo riscrive, e `rest.wgsl`, che si registra dopo il passo); la spinta che trova il segno, un'altra parete (`n₁·n₂ < 0,9`) e il vertice fuori anche da questa lo riporta a `pos − disp` con `disp = 0`. `collide` lega un buffer in più (`vel`, binding 5: tre buffer di memoria invece di due, tabella `PASSES`); nessun dispatch in più.

**Numeri con la regola** (stessa macchina, Apple M6, Metal, release):

| Taglia | 38 | 40 | 42 | 44 | 46 | 48 | 50 | 52 | 54 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| GPU senza regola, passi | 120 | 152 | 128 | 128 | **536** | 120 | 120 | **1.000** | 120 |
| GPU con la regola | 136 | 152 | 128 | 128 | 120 | 128 | 120 | 120 | 128 |
| CPU senza regola, frame | 143 | 149 | 132 | 135 | 387 | 120 | 148 | 1.133 | 130 |
| CPU con la regola | 155 | 149 | 132 | 135 | 119 | 130 | 148 | 120 | 130 |

- **Criterio 1** passa: le nove taglie entro 152 passi; `drape_golden` intero (12 test) 3,7 s in release.
- **Criterio 2** passa: le gonne identiche alla tabella di D95; corpetto 38 coppia 0,123, pelle 1,406 (D95 1,407), riposo 136; 44 identico; 54 coppia 0,218, pelle 1,491, riposo 128. Minimo dalla pelle vera alle altre sei taglie 1,302–1,508 mm.
- **Criterio 3 fallisce.** Regole 5, 6, 7 passano (ruota 38/44/54 riposo 7,30/6,38/7,18 s contro 7,47/6,53/7,70 senza regola, bordo +10,5/+9,7/+8,1 contro +10,5/+9,6/+8,1; abito +1,56%, riposo 7,63 s contro 7,12; manica 3,78 s contro 3,88). In `rest_on_the_distance_field`, confrontato riga per riga con lo stesso solver senza regola (stessa sessione): due righe migliorano (abito 44 su `SdfPlane` a 30 sotto-passi e ruota 44 su `SdfPlane` a 20 passano da "fallisce, non a riposo" a "passa"), **una peggiora: `gonna-ruota` 44, 20 sotto-passi con le cuciture due volte, `Bvh`: da "passa" a "fallisce"**. A riposo per D81 prima (6,22 s contro 6,78), ma all'ultimo frame degli 8 s il vertice più veloce va a **10,4 mm/s** (soglia 10; senza regola 2,4), con 2 frame su 60 sopra 10: vertici del dietro a 7–18 mm dalla pelle, che la pelle non spinge (`collide` +0,0), lo stesso tipo di piega appesa che si muove dopo il riposo già vista in D95. Non è la configurazione del prodotto (30 sotto-passi, campo). Le soglie non sono state toccate.
- **Criterio 4** passa: proptest da 20° a 170° (256 casi) a riposo in 2 s; su un piano inclinato e su una palla le posizioni a ogni sotto-passo e le velocità a ogni passo uguali al byte alla passata di prima. Una asserzione del caso minimo è cambiata con la regola: ad angolo retto il vertice non si ferma più sulla punta a spessore da tutte e due le pareti ma a 0,2 mm da lì, a spessore da una e a 2,2 mm dall'altra (il cuneo lo tiene dove lo trova: l'attrito infinito che D96 dichiara).
- **Criterio 5** passa: parità GPU = CPU a tolleranze invariate; nuovo `a_sheet_wedged_in_an_open_crease_follows_the_cpu` (piega di 120° tra due cilindri che si compenetrano, sul piano di nodi): 5,3·10⁻⁵ mm dopo 10 sotto-passi, 41 vertici tenuti dalla regola a ogni sotto-passo.
- **Criterio 6** passa: `headless --until-still` (abito 44 che cade) `sim.solve` mediana 1,54 ms, 95° percentile 1,85–1,94 (D95: 1,53 e 1,71); `gpu_drape_fall --ignored` passa (GPU − CPU coppia −0,009 / −0,002 mm, pelle +0,000 / +0,001).

**Che cosa resta da decidere.** La regola fa quello che D96 chiede alle due taglie, e il solo criterio che fallisce lo fa su una riga fuori dal prodotto, per 0,4 mm/s all'ultimo frame, su vertici che non toccano la pelle; ma il compito vieta di giudicarlo qui. Le strade: (a) prendere il ramo così com'è con una decisione che dica perché quella riga non conta (riprende il commit, nessun lavoro); (b) lasciare M2 come limite dichiarato, con il controllo delle nove taglie che ora lo misura.

**Non spiegato, non verificato.** Perché alla 46 una piega di 72° vibri con due passate, contro il caso minimo, non è cercato (probabilmente la pendenza del campo trilineare, che gira dentro la cella e non su un piano). Perché la regola cambi la riga della ruota a `Bvh` (vertici lontani dalla pelle) non è cercato: è plausibile un cambiamento caotico della traiettoria, non provato. Chrome e altri tessuti non provati; `cargo test --workspace` intero e il bench completo non rilanciati (come da compito).

**Controprova dell'architetto** (criterio 3 riscritto: vincolanti regole 5–7 e le righe di `rest_on_the_distance_field` a 30 sotto-passi, cuciture una volta, `SdfHalf`; le altre solo scritte). Sonda `sim_probe.rs`, `wedge_counterproof` (CPU, 10 s simulati; con la regola sul ramo, senza su `main`). "Tenuti" conta i vertici non fissati con `disp` esattamente zero dopo la pelle, a ogni sotto-passo: senza la regola ne restano 3–14 a giro, quindi solo conti molto più alti dicono la regola.

| Caso | Riposo (D81) con / senza | Massima dopo il riposo, con / senza | Frame ≥ 10 mm/s dopo il riposo, con / senza | Tenuti dal cuneo, con / senza |
| --- | --- | --- | --- | --- |
| 1. ruota 38, 30×1, `SdfHalf` | 5,63 / 5,63 s | **43,6 / 43,6** mm/s | 2 / 2 | 6 / 6 |
| 1. ruota 44, 30×1, `SdfHalf` | 6,78 / 6,78 s | 6,6 / 6,6 | 0 / 0 | 13 / 13 |
| 1. ruota 54, 30×1, `SdfHalf` | 6,63 / 6,63 s | 6,7 / 6,7 | 0 / 0 | 12 / 12 |
| 2. ruota 44, 20×2, `Bvh` | 6,22 / 5,75 s | **230,6** / 7,2 | **52** / 0 | **90.117** su 12 vertici / 14 su 3 |
| 3. ruota 44, 30×1, `Bvh` | 6,98 / 5,98 s | **21,1** / 7,3 | 1 / 0 | **125.363** su 10 vertici / 3 su 2 |

- **La 1 fallisce alla 38**, ma allo stesso modo senza la regola: sul campo del prodotto la regola non scatta mai sulla gonna a ruota (traccia, riposo e conti identici con e senza), e la 38 del prodotto si risveglia già oggi: 43,6 mm/s in 2 frame dopo il riposo a 5,63 s, poi ferma (0,9 e 0,7 mm/s a 9 e 10 s). La controprova non distingue la regola; non è cercato perché la 38 si risvegli. Per la regola d'esito scritta dal coordinamento D96 resta ritirata.
- **2 e 3, solo scritte:** sulla pelle vera (`Bvh`) la regola scatta di continuo su 10–12 vertici cuciti della cucitura B, sulla linea di mezzo del dietro (v2070 / v3050, v2068 / v3048, v2071 / v3051, v2067 / v3047: 10–18 mila volte ciascuno in 10 s) e la gonna si risveglia (230,6 mm/s a 20×2, 21,1 a 30×1; top al secondo 6–8: 4,4 10,4 11,2 a 20×2, 47,9 a 6 s a 30×1). Ipotesi non misurata: su `Bvh` la normale è la direzione del punto più vicino della mesh, che nella piega tra i glutei può girare di più di 25° tra due spinte, dove il campo del prodotto, più liscio, non gira tanto. Se è così la regola dipende dal collisore, e con un campo più fine (D91) potrebbe scattare anche nel prodotto.

Righe di `rest_on_the_distance_field` prima (senza regola) e dopo (con), stessa sessione; colonne: regola / D81 / più vicino alla pelle vera / il più lontano dei tenuti. Le vincolanti (30 sotto-passi, `SdfHalf`) non peggiorano: identiche, la manica 44 +0,84 → +0,85 mm, l'abito +1,45 → +1,46.

| Capo | Passo | Campo | Senza la regola | Con la regola |
| --- | --- | --- | --- | --- |
| `gonna-ruota` 38 | 30 substeps | Bvh | rule 5 passes / at rest / +1.97 mm ok / 2.01 mm | rule 5 passes / at rest / +1.94 mm ok / 2.01 mm |
| `gonna-ruota` 38 | 30 substeps | SdfHalf | rule 5 passes / at rest / +1.42 mm ok / 4.20 mm | rule 5 passes / at rest / +1.42 mm ok / 4.20 mm |
| `gonna-ruota` 38 | 30 substeps | SdfPlane | rule 5 passes / at rest / +1.46 mm ok / 2.18 mm | rule 5 passes / at rest / +1.47 mm ok / 2.19 mm |
| `gonna-ruota` 38 | 20 substeps, seams twice | Bvh | rule 5 passes / at rest / +1.93 mm ok / 2.01 mm | rule 5 passes / at rest / +1.96 mm ok / 2.01 mm |
| `gonna-ruota` 38 | 20 substeps, seams twice | SdfHalf | rule 5 passes / at rest / +1.42 mm ok / 4.38 mm | rule 5 passes / at rest / +1.42 mm ok / 4.38 mm |
| `gonna-ruota` 38 | 20 substeps, seams twice | SdfPlane | rule 5 passes / at rest / +1.43 mm ok / 2.19 mm | rule 5 passes / at rest / +1.47 mm ok / 2.19 mm |
| `gonna-ruota` 44 | 30 substeps | Bvh | rule 5 passes / at rest / +2.00 mm ok / 2.01 mm | rule 5 passes / at rest / +1.91 mm ok / 2.01 mm |
| `gonna-ruota` 44 | 30 substeps | SdfHalf | rule 5 passes / at rest / +1.48 mm ok / 4.48 mm | rule 5 passes / at rest / +1.48 mm ok / 4.48 mm |
| `gonna-ruota` 44 | 30 substeps | SdfPlane | rule 5 passes / at rest / +1.44 mm ok / 2.15 mm | rule 5 passes / at rest / +1.48 mm ok / 2.15 mm |
| `gonna-ruota` 44 | 20 substeps, seams twice | Bvh | rule 5 passes / at rest / +2.00 mm ok / 2.01 mm | rule 5 FAILS / at rest / +1.92 mm ok / 2.01 mm |
| `gonna-ruota` 44 | 20 substeps, seams twice | SdfHalf | rule 5 passes / at rest / +1.61 mm ok / 4.47 mm | rule 5 passes / at rest / +1.61 mm ok / 4.47 mm |
| `gonna-ruota` 44 | 20 substeps, seams twice | SdfPlane | rule 5 FAILS / NOT AT REST / +1.53 mm ok / 2.16 mm | rule 5 passes / at rest / +1.44 mm ok / 2.16 mm |
| `gonna-ruota` 54 | 30 substeps | Bvh | rule 5 passes / at rest / +2.00 mm ok / 2.01 mm | rule 5 passes / at rest / +1.92 mm ok / 2.01 mm |
| `gonna-ruota` 54 | 30 substeps | SdfHalf | rule 5 passes / at rest / +1.52 mm ok / 3.66 mm | rule 5 passes / at rest / +1.52 mm ok / 3.66 mm |
| `gonna-ruota` 54 | 30 substeps | SdfPlane | rule 5 passes / at rest / +1.56 mm ok / 2.23 mm | rule 5 passes / at rest / +1.49 mm ok / 2.23 mm |
| `gonna-ruota` 54 | 20 substeps, seams twice | Bvh | rule 5 passes / at rest / +2.00 mm ok / 2.01 mm | rule 5 passes / at rest / +1.93 mm ok / 2.01 mm |
| `gonna-ruota` 54 | 20 substeps, seams twice | SdfHalf | rule 5 passes / at rest / +1.50 mm ok / 3.69 mm | rule 5 passes / at rest / +1.50 mm ok / 3.69 mm |
| `gonna-ruota` 54 | 20 substeps, seams twice | SdfPlane | rule 5 passes / at rest / +1.54 mm ok / 2.37 mm | rule 5 passes / at rest / +1.54 mm ok / 2.37 mm |
| `abito` 44 | 30 substeps | Bvh | rule 6 passes / at rest / +2.00 mm ok / 2.01 mm | rule 6 passes / at rest / +2.00 mm ok / 2.01 mm |
| `abito` 44 | 30 substeps | SdfHalf | rule 6 passes / at rest / +1.45 mm ok / 4.36 mm | rule 6 passes / at rest / +1.46 mm ok / 4.35 mm |
| `abito` 44 | 30 substeps | SdfPlane | rule 6 FAILS / NOT AT REST / +1.51 mm ok / 2.19 mm | rule 6 passes / at rest / +1.51 mm ok / 2.20 mm |
| `abito` 44 | 20 substeps, seams twice | Bvh | rule 6 FAILS / at rest / +1.99 mm ok / 2.01 mm | rule 6 FAILS / at rest / +1.95 mm ok / 2.01 mm |
| `abito` 44 | 20 substeps, seams twice | SdfHalf | rule 6 FAILS / at rest / +1.41 mm ok / 4.49 mm | rule 6 FAILS / at rest / +1.41 mm ok / 4.49 mm |
| `abito` 44 | 20 substeps, seams twice | SdfPlane | rule 6 FAILS / at rest / +1.40 mm ok / 2.44 mm | rule 6 FAILS / at rest / +1.40 mm ok / 2.44 mm |
| `corpetto-manica` 44 | 30 substeps | Bvh | rule 7 passes / at rest / +2.00 mm ok / 2.01 mm | rule 7 passes / at rest / +2.00 mm ok / 2.01 mm |
| `corpetto-manica` 44 | 30 substeps | SdfHalf | rule 7 passes / at rest / +0.84 mm ok / 2.17 mm | rule 7 passes / at rest / +0.85 mm ok / 2.17 mm |
| `corpetto-manica` 44 | 30 substeps | SdfPlane | rule 7 passes / at rest / +1.34 mm ok / 2.15 mm | rule 7 passes / at rest / +1.34 mm ok / 2.15 mm |
| `corpetto-manica` 44 | 20 substeps, seams twice | Bvh | rule 7 passes / at rest / +2.00 mm ok / 2.01 mm | rule 7 passes / at rest / +2.00 mm ok / 2.01 mm |
| `corpetto-manica` 44 | 20 substeps, seams twice | SdfHalf | rule 7 passes / at rest / +1.12 mm ok / 2.20 mm | rule 7 passes / at rest / +1.11 mm ok / 2.21 mm |
| `corpetto-manica` 44 | 20 substeps, seams twice | SdfPlane | rule 7 passes / at rest / +1.60 mm ok / 2.19 mm | rule 7 passes / at rest / +1.60 mm ok / 2.19 mm |

## Da T22 — tessuto nel documento (2026-12-03; `151f996`, `8bbcf9b`, `8d3d2e3`)

**Dove sta la chiave.** `mou_sim::fabric::FabricPreset` (Tela default, Jeans, Seta, Jersey, Lana), riesportato da `mou-core` come `FabricPreset`: niente doppione. Porta `serde` e `ts-rs` (dipendenze già del workspace, nuove per `mou-sim`) perché i nomi nel file e il tipo TypeScript stiano con l'enum. Nomi serializzati permanenti: `tela`, `jeans`, `seta`, `jersey`, `lana` (rinominarli chiede una migrazione). `FabricPreset::ALL` è l'ordine delle pastiglie. Non va confuso con `mou_sim::cpu::Fabric`, i numeri del solver.

**Nel documento.** `Document.fabric`, `serde(default)`, non scritto se Tela: schema 1, i file di prima e quelli in Tela restano gli stessi byte. Una chiave sconosciuta rende il documento `invalid` con il motivo di serde (`unknown variant `cotone`, expected one of `tela`, …`).

**Comando.** `Edit::SetFabric { fabric }`, inverso esatto, etichetta `setFabric`, nessuna chiave di fusione: un tocco è un passo di Annulla (è nella lista dei "tocchi" di `Engine::edit`, che chiude il gesto); il tessuto che c'è già non fa nulla. Bit `Dirty::FABRIC`, a parte da `AVATAR`: il corpo, le curve e il cartamodello non si ricalcolano. Lo stato va in `AvatarView.fabric` (dove sta l'agio).

**Punti di aggancio.**
- **T21:** i numeri dei preset in `mou-sim/src/fabric.rs` (per esempio `FabricPreset::params() -> cpu::Fabric`), più i quattro numeri e i due colori di `ClothStyle` per `set_cloth_style` (nota di T25).
- **T23:** `app::solver_fabric(preset)` in `crates/mou-core/src/app.rs` è l'unico posto dove il tessuto del documento arriva alle uniformi del solver; oggi restituisce `Fabric::TELA` per tutti. `Engine::refresh_fabric` (in `engine.rs`) oggi **rimette addosso** il capo (`DrapeScene::request_pose`: nuova revisione, posa e impacchettamento rifatti, nessun pezzo rimagliato), perché il ciclo di frame non sa svegliare un capo fermo senza una nuova revisione. D72 vuole solo uniformi: T23 sostituisce lì la posa con un risveglio (il capo riparte da dove è, con le uniformi nuove).
- **T24:** le pastiglie mandano `{"type":"edit","edit":{"type":"setFabric","fabric":"seta"},"gesture":n}` e leggono `avatar.fabric`; l'etichetta di Annulla è già `strings.editLabel.setFabric` ("Tessuto"). Il client finto applica il tessuto a `avatar.fabric`.

**Test.** `mou-sim` `fabric::tests` (nomi permanenti); `mou-core` `edit::tests::set_fabric_*`, `doc::tests::the_fabric_is_tela_when_missing_*`, `tests/fabric_edit.rs` (proptest dell'inverso esatto, proptest dei tocchi nella storia, un passo per tocco, sezione dell'avatar, corpo e cartamodello intatti), `tests/file_json.rs` (`a_fabric_goes_round_and_unknown_fabrics_are_refused`: giro di `seta` agli stessi byte, Tela uguale al byte al golden di prima, chiavi ostili rifiutate; i file ostili e il proptest del documento passano anche per `fabric`), `tests/drape_protocol.rs` (`another_fabric_wakes_the_garment`).

**Non fatto.** Parametri diversi per preset (T21); risveglio senza posa (T23); pastiglie ed e2e del tessuto (T24); tessuto per pezzo (D72: dopo).

## Da T20b — golden di caduta di ruota, manica e abito; la fessura dell'abito (2026-12-03; `6ec2e2d`, `b230042`, `504c28b`)

**In breve.** `drape_golden.rs` ha i cinque capi a specchio a 38, 44 e 54 nel prodotto (`App`, GPU, 30 sotto-passi, cuciture una volta, Tela, velocità 4): **nove casi nuovi, tutti passano**, soglie quelle di T19, nessun `#[ignore]`. Il golden intero (21 test, due cadute ciascuno) sta in **28,8 s in release su un filo**, 9,7 s in parallelo: nessuna taglia dietro `--ignored`. In debug non misurato. **m3 chiuso.** **La fessura dell'abito è attraversamento tra teli** (davanti e dietro della gonna si passano attraverso vicino alla cucitura del fianco, dal passo 21): non corretta, per regola d'arresto.

**Che cosa afferma in più.** `gonna-ruota`: vita come regola 5 (D84, come `gonna-piega`) e orlo in quota tra i pezzi entro 15 mm (quota media dell'orlo mesh per mesh, il giro libero con il coseno minimo come `hem_level` della sonda). `corpetto-manica`: ogni fondo arricciato (giro `Cord`) ≤ ×1,05 del suo cordone (`rest1`), letto come `Loops::now` della sonda. **m3:** un vertice oltre 30 mm dalla pelle vera è letto dal segno del campo (lontano dalla pelle vale ±`BAND_MM`, con il segno del numero di avvolgimento): se è dentro conta come sotto la pelle. Controllo del controllo, in ogni caso: il centro della pelle in una fascia di 30 mm all'altezza del giro `High` deve risultare "lontano e dentro" (passa in tutti i 21).

| Capo | Taglia | Coppia peggiore, mm | Media | Minimo dalla pelle, mm | Oltre 30 mm (dentro) | Ordito | Fermo, passo (s simulati) | In più |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `gonna-ruota` | 38 | 0,062 | 0,001 | 1,416 | 1.610 (0) | +0,23% | 336 (5,60) | vita 610,5 / 599,9 (+10,6), quota −0,3; orlo 0,1 mm |
| | 44 | 0,210 | 0,003 | 1,481 | 1.750 (0) | +0,30% | 408 (6,80) | 730,2 / 720,5 (+9,7), −0,2; orlo 2,7 |
| | 54 | 0,042 | 0,001 | 1,519 | 2.059 (0) | +0,19% | 400 (6,67) | 950,4 / 941,7 (+8,7), −0,3; orlo 4,9 |
| `corpetto-manica` | 38 | 0,165 | 0,006 | 1,325 | 113 (0) | −0,28% | 192 (3,20) | fondo ×1,001 |
| | 44 | 0,252 | 0,005 | 0,842 | 118 (0) | −0,13% | 224 (3,73) | ×1,000 |
| | 54 | 0,182 | 0,005 | 0,789 | 80 (0) | +0,01% | 224 (3,73) | ×1,000 |
| `abito` | 38 | 0,628 | 0,016 | 1,522 | 1.717 (0) | +1,67% | 336 (5,60) | — |
| | 44 | 0,271 | 0,011 | 1,451 | 1.853 (0) | +1,46% | 384 (6,40) | — |
| | 54 | 0,195 | 0,009 | 1,484 | 2.373 (0) | +1,41% | 392 (6,53) | — |

- I sei casi di prima hanno gli stessi numeri di T19b; i vertici oltre 30 mm sono 889 / 1.184 / 1.831 su `gonna-piega` e 0–7 sul corpetto, **nessuno dentro** in nessuno dei 21.
- **Tempo fino a fermo** (scritto, non affermato; la velocità della caduta è una decisione aperta dell'utente): sopra 5 s la ruota 44 e 54 (6,80 / 6,67) e l'abito 44 e 54 (6,40 / 6,53); la manica a 3,2–3,7 s.
- **Margini stretti:** abito 38, coppia 0,628 mm (la più aperta dei 21) e ordito +1,67% (0,33 dal limite); manica 54 a 0,789 mm dalla pelle e 44 a 0,842 (il seno, come T14b).
- Non aggiunto: il triangolo d'ordito peggiore di m2 (per T29, senza soglia).

### La fessura dell'abito alla 42 (agio 5, forma 1)

Sonda `crates/mou-core/tests/dress_side.rs` (`--ignored`): stessa configurazione della schermata (golden `abito` alla 42, `SetForm 1`, `SetEase 5`), e la 44 accanto.

1. **Geometria, ed è cucita fino all'orlo.** 309 coppie (44: 313), nessuna cucitura non cucita, 0 lati spaiati, 0 catene e lati aperti. Giri di bordo libero: scollo (`High`), due giromanica, orlo (y 470–495, nessun tratto in salita lungo il fianco). I lati di bordo che non sono né cuciti né su un giro sono 16, tutti delle pince del corpetto (y 1120–1316): **sul fianco della gonna nessuno**. Davanti (mesh 3) e dietro (mesh 4 / 5) finiscono nello stesso punto in ogni sezione (alla 42 da (184, 900, 29) a (277, 550, 4)). Coppia più aperta 0,258 mm, in vita.
2. **I teli si attraversano.** Nella posa no. **Dal passo 21** (0,35 s, durante la crescita) all'orlo vicino al fianco (y 480–513, 5 triangoli del davanti e 3 del dietro); alla 44 dal passo 31 (y 694–736). A riposo, **per lato, 67 triangoli del davanti (su 3.576) e 46 del dietro (su 1.838) passano attraverso l'altro telo**, da y 477 a 852 (dal fianco all'orlo); alla 44 69 e 48. La sezione a y 640 della 42: il davanti dal centro arriva a (189, 70), gira indietro e corre **dietro** il dietro fino a z −19 (x 221), poi torna alla cucitura (256, 6); il dietro dal centro dietro viene **avanti** fino a z +25 (x 209) e va alla cucitura. Si incrociano a x ≈ 183; tra x 183 e la cucitura il dietro sta davanti al davanti, fino a ~42 mm a metà (y 800: incrocio a x 190, 18 mm; y 720: 34 mm). Dal davanti in quella fascia si vede quindi il dietro **dall'interno**: il rovescio (solo ambiente al 70%), una banda scura dal fianco (y ≈ 850) all'orlo, con il bordo esterno sulla cucitura; dal fianco, la piega dove i due teli si passano attraverso è la fessura.
3. Non guardato il verso delle facce: la causa è già al punto 2.

**Causa: attraversamento tra teli** (senza autocollisione nulla impedisce al davanti e al dietro, uniti solo da coppie a lunghezza zero, di ruotare attorno alla cucitura e passarsi attraverso). **Fuori dalla M4 per decisione: non corretto.** Presunto, non isolato: lo innesca la crescita del ventaglio (sbieco al fianco, area ×0,27 → 1 in 1,5 s), che spinge la svasatura in eccesso in una piega, il davanti verso l'interno e il dietro verso l'esterno.

**Non spiegato:** alla 44 la sonda misura la stessa cosa (69 / 48 triangoli, il dietro avanti fino a 38–55 mm a metà lente), ma nella schermata quasi non si vede; non cercato perché (luce, inquadratura o forma della lente: non misurato).

**Proposte, in ordine di costo.**
- *Cerniera sulle cuciture* (presunta, non provata): oggi la cucitura è una cerniera libera; una flessione tra i due triangoli che stanno ai due lati di ogni coppia (una `Hinge` in più nell'impacchettamento, a riposo piatta come una cucitura aperta a ferro) toglierebbe ai due teli la rotazione che li fa scambiare vicino al fianco. Dati in `sew.rs` / `pack.rs`, nessuna passata in più; cambierebbe i byte di `sim_pack_golden` e le cadute.
- Autocollisione locale tra pezzi cuciti, solo vicino alle cuciture (la soluzione vera, fuori dalla M4).
- Nel golden, il conto dei triangoli che si attraversano tra pezzi, senza soglia finché non c'è un rimedio (la sonda lo calcola in `f32`, non con predicati esatti).

### A margine: perché la `gonna-ruota` 38 si risveglia nella sonda CPU

`wheel_38_wakes` (`sim_probe.rs`, `--ignored`, configurazione del prodotto su CPU, 10 s): riposo D81 a 5,63 s; fino al frame 388 il più veloce è sull'orlo dietro (y 499, 5–9 mm/s, sotto la soglia). Ai frame **421–422 e 433–434** (7,0 e 7,2 s) un vertice solo, **v114 e il suo specchio v1012 in (±84,5, 1027,7, 109,0)**: sul giro della vita (`High`, con la fettuccia), davanti, a campo 2,07–2,10 mm (a contatto, spessore 2). La velocità si rovescia da un frame al successivo (+30,2, −6,9, +24,9 → −28,2, +6,5, −28,1 mm/s, quasi tutta tangente alla pelle): uno scatto di due frame a contatto, non la coda dell'orlo. Perché parta a 7 s: non cercato (il tempo di 10 minuti). Nel prodotto non si vede: il solver dorme dal passo 336.

**Non verificato.** Il golden in debug (il passo `test` di `check.mjs`); Chrome; altre GPU; le taglie fuori da 38, 44, 54 per i tre capi nuovi; la fessura sui golden senza agio (sonda solo a 42 e 44 con agio 5).

## Da T20c — cerniere attraverso le cuciture: provate sulla CPU, non reggono (2026-12-03; `e2fb8ea`; sonda sul ramo `m4-t20c`, `a204f34`, non unito)

**In breve.** Regola d'arresto del passo 1 scattata. Con una cerniera piatta su ogni segmento di cucitura tra due teli le cuciture non si piegano più e il centro dietro non si attraversa più, ma **davanti e dietro della gonna si attraversano lo stesso, lontano dalla cucitura del fianco** (22–115 triangoli per lato contro la soglia di 2). Niente è entrato nel prodotto; D97 non è stata scritta.

**Che cosa si è provato.** Sonda `seam_hinge_probe.rs` sull'oracolo CPU nella configurazione del prodotto (15 mm, 30 sotto-passi, cuciture una volta, `SdfHalf`, `pack_taped`, Tela, 8 s dalla posa), `abito` alla 42 e alla 44 con forma 1 e agio 5 (il capo di `dress_side.rs`); 12 s in release.
- **La cerniera** di un segmento di cucitura (lato `u v` di un telo cucito a `u' v'` dell'altro, triangoli `u v a` e `u' v' b`) è `[u, v, a, b]`: il lato del telo che viene prima nel capo e il vertice opposto in ciascun telo. Pesi di Bergou et al. 2006 come `hinges_from_uv`, con le cotangenti di ogni triangolo lette sulla propria carta (i due triangoli stesi lato contro lato: una cucitura aperta a ferro) e il fattore `1/(A0 + A1)`. Rigidezza ×m = pesi × √m: stessa passata `bend`, nessuna uniforme.
- **Su quali cuciture:** tutte le `Join` con i due lati lunghi uguali entro il 2% e i centri chiusi; non i labbri delle pince (`Dart`). Nell'abito le 11 `Join` sono tutte pari: 218 cerniere in più alla 42 (su 14.018) e 220 alla 44 (su 14.521); le 4 pince (72–74 segmenti) restano libere.
- **Due varianti di rigidezza:** ×1 (la tela) e ×4 (i margini aperti a ferro).

| Taglia | Cerniere | Davanti × dietro, per lato | Quote, mm | Dietro × dietro al centro | Segmenti piegati oltre 90° a 8 s: fianco (72), centro dietro (36) | Teli scambiati a metà lente, fino a | Riposo |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 42 | nessuna (oggi) | 67 + 46 | 477–852 | 52 + 51 | 46, 28 | 56 mm | 5,40 s |
| 42 | ×1 | 96–100 + 68–71 | 469–821 | 0 | 0, 0 | 144 mm | 7,12 s |
| 42 | ×4 | 111–112 + 81 | 472–853 | 0 | 0, 0 | 31 mm | 6,48 s |
| 44 | nessuna (oggi) | 69 + 48 | 474–853 | 45 + 46 | 39, 32 | 62 mm | 6,87 s |
| 44 | ×1 | 21–22 + 22 | 716–825 | 0 | 0, 0 | 25 mm | 6,73 s |
| 44 | ×4 | 115 + 81 | 475–866 | 0 | 0, 0 | 43 mm | 6,45 s |

Soglia scritta prima: al più 2 triangoli per lato e non più di 3 mm di rovescio. I triangoli sono quelli di un telo che passano attraverso l'altro, lontano dalla cucitura (conto in `f32` come in T20b; senza cerniere i numeri del fianco sono quelli di T20b sulla GPU, al triangolo). La colonna dei teli scambiati è la distanza tra i due teli a metà tra l'incrocio e la cucitura, il massimo ogni 20 mm di quota. Coppia più aperta 0,24–0,32 mm e ordito del pezzo peggiore +1,47…+1,54% in tutte e sei le corse; 23–29 ms a passo, uguale con e senza.

**Che cosa dice.** L'ipotesi era giusta a metà.
- **Vero:** senza cerniere le cuciture si piegano davvero. A 1 s alla 42 sono oltre 90° 62 segmenti su 72 del fianco (11 oltre 150°) e 30 su 36 del centro dietro (24 oltre 150°); alla 44 48 e 27. Con le cerniere **nessun segmento di nessuna cucitura passa i 90°** a 1, 2 e 8 s, a ×1 come a ×4, e **il centro dietro non si attraversa più** (da 45–52 triangoli per metà a zero, in tutte e quattro le corse).
- **Falso:** al fianco i due teli si attraversano comunque, nel corpo del telo. La cerniera lega l'angolo tra i due triangoli sul filo della cucitura, non chi sta davanti a chi una maglia più in là: lo scambio non avviene più sul filo durante la crescita (0 triangoli a 1 s, contro 247 / 255 senza) ma tra 1 e 2 s, a crescita finita (171–386 triangoli a 2 s). ×4 non è meglio di ×1 (alla 44 115 contro 22; alla 42 112 contro 100): non c'è una tendenza da inseguire.
- Al fianco serve l'autocollisione tra pezzi cuciti (fuori dalla M4), come scritto in T20b.

**Misurato in più: anche il centro dietro, nel prodotto di oggi.** Le due metà del dietro della gonna si attraversano lungo la cucitura del centro dietro: sulla GPU 49 + 48 triangoli alla 42 (y 478–915) e 47 + 47 alla 44 (y 480–875). T20b contava solo i fianchi; `dress_side.rs` (`how_many_triangles_cross`) ora conta anche questo.

**Codice.** Nel prodotto nulla: `pack.rs`, `sew.rs`, `color.rs`, shader e golden di byte non toccati. Su `main` solo `e2fb8ea` (la riga in più di `dress_side.rs`). La sonda e `tests/common/crossings.rs` (i triangoli che si attraversano tra ogni coppia di teli, la lente) sono sul ramo locale `m4-t20c` (`a204f34`), non unito:
`cargo test -p mou-core --release --test seam_hinge_probe -- --ignored --nocapture`.

**Non provato** (regola d'arresto: due varianti, poi fermi). Cerniere sulle sole cuciture di centro (dove da sole tolgono l'attraversamento: è l'unico pezzo dell'ipotesi che ha retto, ma solo su due taglie di un capo e solo sulla CPU; al fianco con le cerniere alla 42 va peggio); cerniere sulle pince; rigidezze oltre ×4 o sotto ×1; due cerniere simmetriche per segmento; riposo non piatto. Nulla sulla GPU con le cerniere, nulla sui 21 golden di caduta né sulle regole 5–7, nessun altro capo (`gonna-ruota` non misurata).

## Da T24
- Le cinque pastiglie (Tela, Jeans, Seta, Jersey, Lana) stanno nel riquadro "Addosso" (`WornSwitch.tsx`, logica in `wornLogic.ts`: `showFabrics`, `chooseFabric`), solo con il capo addosso (preparing/falling/still); un tocco = un gesto con `setFabric`, la attiva non manda nulla.
- Sul telefono stanno in una riga che scorre in orizzontale dentro il riquadro; il riquadro però copre ancora spalle e petto dell'abito (come già prima di T24, una riga più basso): per T23 o per la rifinitura, valutare di ridurlo o spostarlo.
- Schermate: `addosso-seta[-telefono]` in `out/prove/M4-b/schermate/`; `addosso-non-disponibile[-telefono]` falliscono da prima (il corpetto ora si mette addosso davvero, la frase non compare più).

## Da T21 — preset di tessuto (2026-12-03; `35ebf9e`, `c15a94f`, `3c5998f`)

**Dove.** `FabricPreset::fabric() -> cpu::Fabric` e `FabricPreset::look() -> fabric::Look` (i quattro numeri non di colore di `ClothStyle`) in `mou-sim/src/fabric.rs`. Tela è `Fabric::TELA` al bit (test in `fabric.rs` e in `app.rs`): golden e byte invariati. `app::solver_fabric(preset)` restituisce i numeri del preset; `App::style_cloth` dà al renderer `cloth_style(preset)` (lucentezza del preset sui colori della tela) solo quando il tessuto cambia. I colori restano quelli della tela per tutti. **Nessun tessuto è misurato:** valori di partenza dalla metà degli intervalli tipici KES-F o in rapporto a Tela, scritti accanto a ciascun numero.

| Preset | g/m² | ordito | trama | sbieco | piega | attrito | sheen / rugosità | gloss / rugosità |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Tela | 150 | 1,2e6 | 1,0e6 | 1,0e5 | 8,0e3 | 0,40 | 0,35 / 0,6 | 0,25 / 0,7 |
| Jeans | 380 | 3,0e6 | 2,0e6 | 2,2e5 | 8,0e4 | 0,50 | 0,30 / 0,7 | 0,15 / 0,8 |
| Seta | 60 | 6,0e5 | 5,0e5 | 2,8e4 | 1,5e3 | 0,25 | 0,55 / 0,35 | 0,80 / 0,3 |
| Jersey | 180 | 1,5e5 | 5,0e4 | 1,4e4 | 3,0e3 | 0,50 | 0,25 / 0,8 | 0,05 / 0,9 |
| Lana | 260 | 8,0e5 | 6,0e5 | 4,5e4 | 1,3e4 | 0,55 | 0,50 / 0,8 | 0,02 / 0,95 |

Unità di `cpu::Fabric`: rigidezze in g/s² (= mN/m), piega in g·mm²/s².

**Misure, CPU, 30 sotto-passi, compressione morbida** (`mou-sim/tests/fabric_presets.rs`; `measure_the_presets` stampa tutto):

| Preset | sbalzo 20 / 30 / 50 mm: abbassamento, mm | striscia 300 mm: dritto / sbieco, mm | piano a 25°, 3 s | 10.000 passi striscia / sfera: a riposo al passo |
| --- | --- | --- | --- | --- |
| Tela | 8,1 / 22,3 / 47,4 | 1,59 / 1,33 | scivola 1.208 mm | 39 / 312 |
| Jeans | 2,5 / 9,9 / 38,1 | 1,61 / 1,37 | fermo | 39 / 399 |
| Seta | 13,4 / 27,3 / 49,2 | 1,57 / 1,38 | scivola 3.942 mm | 37 / 314 |
| Jersey | 16,1 / 28,6 / 49,6 | 1,79 / 2,85 | fermo | 57 / 363 |
| Lana | 8,6 / 22,9 / 47,6 | 1,58 / 1,75 | fermo | 43 / 329 |

- Test d'ordine: sbalzo di 30 mm Seta > Tela > Jeans di almeno 3 mm; sbieco di Jersey ≥ 1,3 volte ogni altro; Lana su 25° resta ferma dove Tela scivola (angoli d'attrito 21,8° e 28,8°). Sbalzi più lunghi non distinguono: oltre 50 mm tutti pendono quasi dritti (piega del solver debole, "Da T05"). Sull'ordito i tessuti tessuti si allungano uguale: la cedevolezza del solver copre la loro; solo Jersey cede per conto suo.
- Nessun preset instabile: ultimi 30 passi sotto 0,11–0,51 mm/s, nessun NaN.

**Capi veri, oracolo CPU con il campo del prodotto, taglia 44** (`mou-core/tests/fabric_garments.rs`, 8 s in release, in parallelo):

| Capo, preset | a riposo (D81) | coppie max, mm | pelle min, mm | ordito del pezzo peggiore |
| --- | --- | --- | --- | --- |
| `gonna-ruota` Tela / Jeans / Seta / Jersey / Lana | 6,78 / 6,28 / 6,13 / 7,15 / 5,77 s | 0,14 / 0,08 / 0,13 / 0,06 / 0,28 | 1,48 / 1,35 / 1,41 / 1,62 / 1,47 | +0,30 / +0,29 / +0,29 / +0,55 / +0,33% |
| `corpetto-manica` Tela / Jeans / Seta / Jersey / Lana | 5,17 / 3,88 / 3,20 / 4,17 / 3,77 s | 0,25 / 0,15 / 0,62 / 0,44 / 0,53 | 0,84 / 0,84 / 0,93 / 0,91 / 1,19 | −0,13 / −0,23 / −0,01 / +0,15 / −0,13% |

**Prodotto, GPU** (`mou-core/tests/fabric_fall.rs`): `gonna-ruota` 44 a `still` dopo 135 frame in Tela, 121 in Seta, 119 in Jeans (4 passi a frame); distanza massima tra le posizioni a riposo Seta–Tela 108,8 mm, Jeans–Tela 72,1, Seta–Jeans 115,3 (soglia 10 mm).

**Nulla avvicinato a Tela, nessun preset uscito.** Nessuna soglia e nessun sotto-passo toccati.

**Non verificato.** I preset sugli altri capi e taglie (golden solo in Tela); la regola 7 sul fondo manica e la regola 5 della vita con preset diversi da Tela; resa vista a occhio (solo il test che gli stili differiscono); GPU diverse da Apple. Il commento di `Fabric::TELA` in `cpu.rs` dice ancora "to be replaced by M4-T21" (file di T20c, non toccato).

**Per T23.** `solver_fabric` è già il preset: il risveglio deve solo smettere di rimettere addosso in `Engine::refresh_fabric`. Lo stile segue `Document.fabric` da sé (`App::style_cloth`), anche senza nuova revisione.

## Da T23 — taglia, cartamodello e tessuto con il capo addosso (2026-12-03; `d795705`, `373f749`, `dce1493`, `81bdd32`, `a50145c`)

**Gesto (D68).** `DrapeInput::hold`: con un gesto aperto (blocco della storia aperto, o trascinamento di linea o di margine/orlo/apertura: `Engine::tool_gesture_open`) e ingressi cambiati la scena non costruisce nulla, nemmeno il campo: `preparing`, capo né disegnato né simulato, pezzi traslucidi. Un gesto che non ha cambiato nulla lascia il capo fermo com'è. Al rilascio: campo della pelle nuova (se cambiata), capo, caduta. Come dice D68, nessuno scostamento. Nuovi accessori: `DrapeScene::field_skin()` (revisione della pelle del campo), `placed_on()` (revisione del corpo del capo), `App::cloth_field()` (revisione del campo sulla GPU).

**Tessuto (D72): risveglio, nessuna ricostruzione.** Nell'impacchettamento non dipende nulla dal tessuto: `pos.w` è l'inverso dell'area nodale (più la tela della fettuccia, `BAND_CLOTH_MM` mm di tela per mm di carta: geometria), le rigidezze per triangolo e cerniera sono metrica di riposo e pesi cotangenti; densità, ordito, trama, sbieco, piega e attrito entrano solo in `Uniforms::new` a ogni passo. Quindi nessun reimpacchettamento: `Engine::refresh_fabric` chiama `DrapeScene::request_wake` (stessa revisione, `wakes()` cresce, `rest_for` azzerato → `falling`). In `App::upload_cloth` un `wakes()` nuovo con la stessa revisione chiama `Motion::wake`: passi dalla posa che continuano (crescita non rifatta), `Watch` e limite di D94c ripartono dal risveglio (`Motion::limit`), lettura in volo scartata, il frame del risveglio non fa passi. Un capo `lost` (esploso, scivolato) si rimette addosso. Nessuno shader né buffer toccato.

**Numeri, `gonna-ruota` 44, Apple, velocità 4** (`drape_worn_edit.rs`, `another_fabric_settles_the_garment_from_where_it_is`): Tela a riposo a 6,80 s simulati; Tela → Seta a riposo **296 passi = 4,93 s simulati** dopo il cambio (a velocità 1 sono anche secondi veri); si sposta in media 6,7 mm (massimo 41,6); Annulla → Tela a riposo in 328 passi (5,47 s), a 1,2 mm medi (6,9 massimo) dalla prima Tela. Cuciture 0,09 / 0,11 mm, pelle ≥ 1,46 mm.

**Tolleranza del confronto con la Seta caduta dalla posa.** Vertice per vertice la Seta svegliata dista 17,2 mm medi (82,7 massimo) dalla Seta caduta dalla posa, quasi quanto Tela (18,5 / 108,8): il riposo dipende dal percorso (attrito, pieghe caotiche; D73: invarianti, non posizioni). Il test controlla: cuciture ≤ 1 mm e pelle ≥ 0,5 mm (criterio 2); quote di centro, vita e orlo entro 3 mm da quelle della Seta caduta (misurate entro 0,5); raggio medio più vicino alla Seta caduta di quanto lo fosse Tela (170,6 contro 167,9; Tela 173,5). Annotato in `DECISIONS.md`: il capo svegliato prende la Seta solo a metà; "Rimetti addosso" dà la caduta piena.

**Regola 2.** Proptest di `tool_edit.rs` con due passi nuovi: `Fabric(k)` (tocco di pastiglia; se la scena era ferma e assestata: stessa revisione, nessuna costruzione) e `Held(mm, mosse)` (fianchi trascinati in 1–4 aggiornamenti, poi rilascio; a metà gesto, fuori da Linee, nessun capo, nessuna costruzione, stessa revisione). `fresh_like` copia anche il tessuto. 400 casi verdi in release (151 s).

**Test GPU** (`drape_worn_edit.rs`): (a) fianchi trascinati per 20 frame più 10 fermi: nessun passo, capo non disegnato, `preparing`, nessun campo nuovo; al rilascio `preparing → falling → still`, un campo nuovo, della pelle del corpo, lo stesso sulla GPU; (b), (c) sopra; (d) 44 → 50: già nel frame della taglia il capo non è disegnato; in ogni frame di questi test un capo disegnato è quello della scena, posato su questo corpo, con il campo di questa pelle sulla GPU. E2E `apps/web/e2e/wornSize.spec.ts` (motore vero, abito): 42 → 50 e Annulla, ciascuno `preparing → falling → still`. Più `drape_protocol.rs`: `a_gesture_builds_the_garment_only_when_it_ends` e `another_fabric_wakes_the_garment` aggiornato.

**Non verificato.** Il risveglio con un capo nascosto (Linee) che torna visibile: logica semplice, non testata sulla GPU. Il riassestamento sugli altri capi e preset (solo ruota 44, Tela ↔ Seta). Il gesto aperto e mai chiuso dalla UI terrebbe il capo in `preparing`: non visto, i tocchi chiudono il gesto.

## Da T33 — l'agio come guscio traslucido (D97, 2026-12-03)

**Cosa cambia.** A capo non disegnato il corpo opaco è `BodyScene::base_positions()` (forma o pelle senza agio): ad agio 0 l'immagine è identica byte per byte a prima (confrontata con HEAD). Con agio > 0 `App::upload_body` scrive anche il guscio (superficie di lavoro) in buffer propri (`ShellUpload`, indici del corpo condivisi) e lo dà al renderer con `set_body_shell` solo quando compare o sparisce; `App::body_shell_drawn()` lo dice ai test. Nel renderer: corpo → capo (se c'è, poi fine) → guscio → pezzi → linee. Il guscio usa `fs_shell` di `body.wgsl` (costanti `SHELL_*`), facce dietro scartate, scrive la profondità.

**Per i task dopo.** Chi aggiunge qualcosa che sta sulla superficie di lavoro lo disegna dopo `draw_shell` e con il depth test, come pezzi e linee. Chi conta pixel "di corpo" senza capo ad agio > 0 deve sapere che sopra c'è il guscio (blu del corpo velato fino al 45% verso la sagoma). `app_cloth_no_alloc.rs`: il `RawLoop` non indossato disegna anche il guscio quando il documento ha agio (l'abito ha 5 mm), altrimenti l'app conta 3 blocchi in più per frame.

**Test.** `crates/mou-core/tests/shell_pixels.rs` (feature `gpu`, 0,1 s in release): forma 1 e 0, sagoma opaca ad agio 20 uguale a quella ad agio 0 salvo 5 pixel di bordo, circa 3.170 pixel di guscio fuori; ad agio 0 nessun guscio e la stessa immagine dopo il giro a 20; una linea sul retro (in Pezzi, estremi 2 px dentro la sagoma, sull'anello del guscio visto dal davanti) si vede dal dietro (192 px) e dal davanti 0 px. Senza scrittura della profondità del guscio il test vede 16 px. `MOU_PIXELS_DUMP` scrive le viste.

**Schermate.** `out/prove/M4-c/schermate/vestibilita-guscio-0.png` e `vestibilita-guscio-20.png` (`screenshots.spec.ts`, `-g vestibilita-guscio`). Le vecchie `vestibilita*.png` (agio 10) mostrano ancora il corpo gonfio: non rifatte.

**Non verificato.** Altre GPU e Chrome su altri sistemi; telefono.

## Da T34 — l'orlo allungato si vede sul corpo (D98, 2026-12-06)

**Cosa cambia.** `DrawList::rebuild` riceve anche `&Edges`: per ogni linea con `drop` > 0 aggiunge, dopo le curve e prima dei nodi, una frangia di trattini (`DrawList::fringes`, costanti `FRINGE_*` in `theme.rs`, direzione in `fall`): istanze della passata delle linee, quindi depth test dopo `draw_shell`, Specchio, niente sotto un capo disegnato, nessun buffer o shader nuovo. L'engine azzera `draw_for` e rinfresca `LinesView` anche su `Dirty::EDGES`. `CurveView` ha `dropMm` e `fanDeg`; la barra di Linee (`linesLogic.hemText`, `ctx-hem`) dice "+50 cm · a ruota" con la linea selezionata.

**Per i task dopo.** Chi cambia la lista delle linee in base ai bordi del documento: la ricostruzione è già legata a `Dirty::EDGES`. Il modo Linee mette via il capo, quindi lì la frangia si vede anche con "Addosso" acceso; in Corpo e Pezzi la nasconde il capo.

**Test.** `crates/mou-core/tests/fringe_pixels.rs` (feature `gpu`, 0,8 s in release; i due test si serializzano: affiancati, una volta su dieci 3 px del corpetto cambiano per i tempi del cartamodello dietro l'edit, non per la passata delle linee): Abito 38 in Linee, 301 px cambiano togliendo il drop, tutti sotto la linea (o fino a 9 px di lato, l'inclinazione dei trattini ai fianchi), fino a 11,8 px sotto; senza drop l'immagine è quella dell'Abito mai allungato (0 px); con il capo addosso e fermo (Corpo) 0 dei 465 px della frangia come sul corpo nudo. Vitest in `linesLogic.test.ts`; e2e `apps/web/e2e/hem.spec.ts` (motore vero).

**Schermate.** `out/prove/M4-c2/schermate/orlo-allungato.png` e `orlo-allungato-selezione.png` (`screenshots.spec.ts`, `-g orlo-allungato`).

## Da T30 — E2E, dispositivo che non regge, guida (2026-12-06)

**C'era già.** `worn.spec.ts` (acceso e spento, frase), `cloth.spec.ts` (capo disegnato, tessuto + Annulla), `wornSize.spec.ts` (taglia + Annulla, stati senza altri), `fallMeasure.spec.ts`. **Aggiunto in `worn.spec.ts`:** (1) un dispositivo con meno buffer di storage (l'init script abbassa `maxStorageBuffersPerShaderStage` letto da `device.limits`): una frase, niente tessuti né "Rimetti", il bottone si spegne, taglia / Annulla / Cartamodello funzionano; (2) le parole "si prepara / cade / fermo" fino a "fermo", "Rimetti addosso" che riporta il capo a `still`, spento e riacceso. WebGPU assente è già in `smoke.spec.ts`.

**Frase.** `deviceLimits` ora dice "Questo dispositivo non regge il capo addosso: tutto il resto funziona" (vale anche per il capo troppo grande).

**Nel core, non fatto.** "Un capo oltre i limiti di dimensione blocca Addosso fino al ricaricamento" è ancora vero: `crates/mou-core/src/app.rs:574-578` (ramo `failed` di `upload_cloth`) mette `set_drape_blocked(Some(DeviceLimits))` e nulla lo toglie mai (solo `app.rs:255` e `app.rs:1073` lo mettono, nessuno passa `None`). Basta togliere il blocco quando una `sync` successiva riesce (o a ogni revisione nuova del capo) e riazzerare `drape_blocked` per quel solo caso, tenendo il blocco per i limiti veri del dispositivo (`app.rs:255`) e `DeviceLost`. Serve un tipo di blocco separato (`TooBig`, oggi stessa chiave `deviceLimits`) per non confonderli.

**Minori.** m2 e m5 di `M4-c-1.md` fatti (pastiglie bloccate nel gesto; elenco dai tipi generati con test). **Guida:** `docs/prova-addosso.md`. **Non verificato:** la guida sulla build `Moulage.app` a mano; il capo troppo grande in e2e (serve il core).

## Da T29 — copertura dei criteri 2, 3, 6 e regressione visiva (2026-12-06)

Inventario prima di scrivere: `crates/mou-sim/tests/drape_golden.rs` non esiste (l'oracolo CPU sta in `cpu_*.rs`); il golden di caduta è `crates/mou-core/tests/drape_golden.rs` (GPU).

| Criterio | Capi × taglie | Coperto da | Esito |
| --- | --- | --- | --- |
| 2: cuciture ≤ 1 mm (media 0,2), pelle ≥ 0,5 mm, ordito ≤ 2%, niente NaN, stessi byte in due cadute | 5 × 38/44/54 | `drape_golden.rs` (T19, T20b) | 15 su 15 passano |
| 2: nessun pixel di corpo dentro il capo (3 viste) | 5 × 44 | `cloth_pixels.rs` (T25) | 0 |
| idem | 5 × 38 e 54 | **nuovo** `every_garment_at_the_ends` | 0 su 10 capi × 3 viste, 7,5 s |
| 3: `abito` 44 fermo in 5 s | abito 44 | scoperto (solo il budget `real/drape_rest_abito_44`, senza misura) | **nuovo** `dress_44_rests_within_five_seconds`, in passi: 5·60·`DRAPE_SPEED`; `#[ignore]`, rosso: fermo al passo 384 contro 300 a velocità 1 (passa a velocità 2: 600) |
| 6: PDF dei sette capi identici a prima della M4 | 7 × 38/44/54, A4 | **nuovo** `pdf_bytes.rs`: lunghezza e FNV-1a 64 pinnati | 21 su 21 identici; la tabella è stata scritta con lo stesso test eseguito su `fdd4367` (chiusura M3, prima di ogni codice M4) e in `main` dà gli stessi 21 valori |
| 6: file col tessuto di default | — | `file_json.rs` (T22) | passa |

**Regressione visiva.** Nessuna immagine di riferimento nel repository: i conti di pixel di `cloth_pixels.rs` (pixel di corpo, errore sul raggio CPU) giudicano la resa senza dipendere dalla GPU e non pesano nulla. Con `MOU_PIXELS_DUMP` si scrivono le viste per guardarle.

**Costo.** I due test nuovi che girano sempre aggiungono circa 8 s in release (7,5 + 0,5); l'ignorato 1,8 s.

## Da T28 — prestazioni: 50 mila vertici, abito in Chrome, 10 mm (2026-12-06; `60ade61`, `d3fd303`, `b8f3601`, `a7446e4`, `81be288`)

**Esito: criterio 4 nel budget, nativo e in Chrome; nessuna ottimizzazione.** Apple M6, Metal, release, macchina scarica (load 1,6–2,2), nessun altro lavoro. Chrome 158, adattatore `apple` / `metal-3`, non di ripiego, `timestamp-query` presente. Come in T16b: budget sul 95° percentile, il massimo è il primo frame a freddo e si riporta soltanto. `node scripts/check.mjs --only=bench` verde, nessun avviso (942 s).

**Criterio 4 e budget delle passate (nativo, ms; mediane di 120 frame).**

| Id | Caso | Misurato | Budget |
| --- | --- | --- | --- |
| `gpu/sim` | 50.451 vertici, 100k triangoli, 15 sotto-passi (8 colori, 17 dispatch a sotto-passo) | **3,24–3,25** | 8 |
| — | lo stesso a 30 sotto-passi (il prodotto, D86) | 6,48 | (8) |
| `gpu/sim_normals` | 50 mila vertici | 0,056 | 0,5 |
| `gpu/main` | abito a riposo (5.401 v, 9.958 t) | 0,041 (CPU del frame 0,016) | 6 |
| `gpu/main` | capo da 100 mila triangoli (`main_cloth`) | 0,32 | 6 |
| `gpu/main` | **guscio dell'agio**, agio 20, senza capo (m6) | 0,09–0,17 (senza agio 0,059) | 6 |
| `gpu/sim_abito_fall` | abito 44 che cade, `sim.solve` per frame, velocità 2 (due passi) | 95° **3,12**, mediana 3,11, max 9,3–9,7 (primo) | 8 |
| `real/drape_rest_abito_44` | da "Addosso" a fermo, orologio a 60 Hz, preparazione inclusa | **3.800–3.833 ms** (36–38 frame di preparazione + 192 di caduta) | 5.000 |

**Profilo di un frame che cade (nativo, `headless --falling`, mediane per passata).**

| Passo | Vertici | `sim.solve` (un passo) | `sim.rest` | `sim.normals` | `main` | GPU del frame (2 passi) | CPU del frame |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 15 mm | 5.401 | 1,55 | 0,022 | 0,004 | 0,043 | 3,16 | 0,34 |
| 10 mm | 11.894 | 2,30 | 0,044 | 0,006 | 0,052 | 4,68 | 0,34 |

**Caduta dell'abito 44 dalla posa al riposo** (nativo: 3 esecuzioni, 2 a 10 mm; Chrome headless: 3; Chrome con finestra a 120 Hz: 2; intervalli da esecuzione a esecuzione; `sim.solve` e frame GPU sommati sui passi del frame).

| Config | Ambiente | `sim.solve` mediana / 95° / max | Frame GPU 95° / max | Tempo di frame (rAF) mediana / 95° / max, oltre 17,5 | Riposo: passi, s simulati | Da "Addosso" a fermo |
| --- | --- | --- | --- | --- | --- | --- |
| **prodotto** 15 mm, 30 × 1, velocità 2 | nativo | 3,11 / 3,12–3,13 / 9,3–9,7 | 3,18–3,19 / 9,7 | — | 384, 6,40 | **3,80–3,83 s** |
| | Chrome headless | 6,75–7,14 / 8,0–10,2 / 9,7–11,1 | 8,1–10,4 / 9,8–11,5 | 16,67 / 16,67 / 16,67, **0** | 384, 6,40 | 4,03–4,04 s |
| | Chrome finestra | 4,06–4,26 / 5,44–5,51 / 10,2 | 5,7–5,9 / 10,6 | **8,33 / 9,82–9,86 / 10,3**, **0** | 384, 6,40 | **3,57 s** |
| 15 mm, velocità 1 (come prima di D100) | nativo | 1,55 / 1,56–1,73 / 3,1–5,3 | 1,62–1,78 / 3,2–5,4 | — | 384, 6,40 | circa 7,0 s (385 + 36 frame) |
| | Chrome headless | 5,31 / 5,57 / 6,2–6,6 | 5,70 / 6,4–6,9 | 16,67 fissi, 0 | 384, 6,40 | 7,25–7,26 s |
| | Chrome finestra | 5,37–5,57 / 5,70–5,77 / 6,0–6,3 | 6,2–6,3 / 6,5–6,8 | 8,33 / 9,82–9,87 / 10,3, 0 | 384, 6,40 | 6,79 s |
| **10 mm**, 30 × 1, velocità 2 (solo scritto) | nativo | 4,60–4,61 / 4,63 / 12,5–14,5 | 4,72–4,73 / 12,6–14,7 | — | 368, 6,13 | 3,67 s |
| | Chrome headless | 6,36–6,88 / 6,69–8,0 / 11,1–12,3 | 6,8–8,1 / 11,3–12,4 | 16,67 fissi, 0 | 368, 6,13 | 3,91–3,93 s |
| | Chrome finestra | 5,24–5,37 / 5,64 / 10,7–11,3 | 5,96 / 11,3–11,6 | 8,33 / 9,76–9,86 / 10,3, 0 | 368, 6,13 | 3,45 s |

- "Da Addosso a fermo" in Chrome è misurato dal `performance.now()` subito prima del clic al timestamp rAF del frame che trova il riposo (`onToRestS` di `fallMeasure.spec.ts`); nel nativo è `simulatedRestMs` (tempo simulato, non orologio), il tempo dell'app a 60 Hz (vale se ogni frame sta nei suoi 16,7 ms, come qui).
- Con finestra lo schermo va a 120 Hz: a velocità 2 un passo a frame (0–12 frame senza passo su 383); in headless i rAF sono a 60 Hz fissi, due passi a frame, e il ritardo della GPU non si vede nel tempo di frame: lì vale il frame GPU, al massimo 11,5 ms, dentro i 16,7.
- **Rispetto al 2026-12-03 (D100):** nessun frame oltre 17,5 ms, confermato; `sim.solve` al 95° in headless a due passi era 6,7–8,6 ms, oggi 8,0–10,2 ms (una corsa su tre a 8,0). Non indagato: stesso codice del solver; presunte le frequenze della GPU in headless (come in T16b). Il budget `gpu/sim_abito_fall` è nativo (3,12 ms).
- **10 mm costa in Chrome quasi come 15 mm** (95° con finestra 5,64 contro 5,44–5,51 ms) mentre nel nativo costa 1,5 volte (2,30 contro 1,55 ms a passo): in Chrome il passo è dominato da un costo fisso per dispatch (30 × 17 = 510 dispatch a passo), non dai vertici. Presunto, non indagato. A 10 mm l'abito si ferma prima (368 passi) e i frame restano entro 10,3 ms con finestra. Nessuna costante cambiata: solo scritto, come chiedeva il piano.
- Il nativo a 50 mila vertici e 30 sotto-passi (6,48 ms) resta sotto 8: il margine per un capo grande al prodotto c'è, ma in Chrome (circa 2,5× il nativo a passo) non ci sarebbe; non misurato in Chrome a 50 mila vertici.

**Strumenti.** `headless`: velocità del prodotto se non si dà `--speed`; `simulatedRestMs` (tempo simulato, non orologio) e `preparingFrames` nel JSON di `--until-still`; `--step MM` (`Engine::set_drape_step_mm`, `DrapeScene::set_step_mm`, solo misura: rimaglia e riposa); `--bare --ease MM` per il guscio, `"shell"` nel JSON. `bench.mjs`: passo 3a (guscio, budget `gpu/main`), `real/drape_rest_abito_44` nel passo 3e (non più "benchmark not written yet"). Web: `__mouE2E.measure.step(mm)` (`MouApp.measureStep`), fuori dal protocollo; `fallMeasure.spec.ts` misura prodotto, velocità 1 e 10 mm (la config B 20 × 2 di T16b è tolta).

**Capo troppo grande (da T30).** Nuovo motivo `tooBig`: un capo i cui buffer superano i limiti del dispositivo è `unavailable` per quella revisione soltanto (stesso meccanismo di `unstable`, `Engine::set_drape_too_big`); il capo dopo (più corto, più stretto, un altro corpo, un altro documento) si riprova. `deviceLimits` (limiti mancanti all'avvio) e `deviceLost` restano blocchi definitivi. "Rimetti addosso" non è offerto (rifarebbe lo stesso capo). Test `a_garment_too_big_for_the_device_blocks_only_itself` (`app_cloth.rs`): dispositivo con `max_storage_buffer_binding_size` che lega la gonna (275.776 B) ma non l'abito (464.672 B).

**Allocazioni.** Il frame che cade (T17: circa 706 blocchi, tutti dentro wgpu) non è stato indagato oltre: `app_cloth_no_alloc` resta verde (l'app non alloca più delle stesse chiamate wgpu dirette), ora a velocità 1 come il suo ciclo di confronto.

**Non misurato:** GPU integrate non Apple, Windows/Linux, altri browser; Chrome con finestra a 60 Hz (due passi a frame visti solo in headless); Chrome a 50 mila vertici; il capo troppo grande in e2e (solo vitest della frase e il test nativo).

**Misura in Chrome (correzione M3 della revisione M4).** `fallMeasure.spec.ts`, configurazione prodotto, ora afferma abito 44 fermo entro 5 s dal clic su "Addosso" (`onToRestS`) e al più il 5% dei frame oltre 17,5 ms; gira da sola con `npm --prefix apps/web run measure:fall` (tre configurazioni) e dentro il passo `bench` di `check.mjs` (solo la configurazione prodotto, circa 30 s; saltata con un avviso se non c'è Chrome con WebGPU, e in `--ci`). `bench.mjs` confronta anche `gpu/frame` (95° del frame GPU della caduta, budget 14 ms) e chiama `simulatedRestMs` il tempo di `headless` (orologio simulato a 60 Hz, non tempo vero).

## Da M4-1 M2 — da dove vengono le allocazioni del capo che cade (2026-12-06)

Abito 44, Tela, 30 sotto-passi, una passata dei legami: 10 colori di triangoli, 3 di legami, cerniere, una fettuccia, pelle due volte, cioè 20 dispatch a sotto-passo e circa 600 a passo, tutti in una sola compute pass. Contatore di dhat del test, Metal (Apple M-series, wgpu 30.0.2), sonda temporanea che chiama `ClothState::encode_*` e misura ogni sito di chiamata; blocchi a frame con due passi (velocità del prodotto), senza timer.

| Sito | `cargo test` (debug_assertions) | `--release` |
|---|---:|---:|
| `create_command_encoder` | 4 | 4 |
| `encode_step` (scrittura del blocco nell'anello, copia, registrazione di circa 600 dispatch) | 28 + 24 | 25 + 22 |
| `encode_rest` (un frame su 8) | 0,5 | 0,5 |
| `encode_normals` | 3,9 | 3,9 |
| `CommandEncoder::finish` | 7 714 | 1 276 |
| `Queue::submit` | 17,9 | 16,9 |
| map della lettura del riposo, `poll` | 0,4 | 0,4 |
| **frame senza disegno** | **7 793** | **1 348** |
| frame dell'app con il disegno (`app_cloth_no_alloc`, 120 frame) | 7 828 | 1 371 |

`finish` cresce con i sotto-passi: in release da 107 blocchi (1 sotto-passo) a 1 276 (30), cioè 40,3 a sotto-passo per due passi, **circa un blocco a dispatch**. Con dhat e i backtrace (sotto `command_encoder_finish`, dove wgpu-core traduce la pass registrata in comandi Metal):

- **circa 1 blocco a dispatch, in ogni build:** `wgpu_core::command::compute::State::flush_bindings` → `CommandEncoder::drain_barriers` raccoglie le transizioni di uso del dispatch in un `Vec<BufferBarrier>` nuovo (ogni dispatch è un usage scope a sé, e le posizioni passano da scrittura a lettura a ogni dispatch);
- **circa 5 blocchi a dispatch, solo con `debug_assertions`:** `objc2::verify::verify_method_signature` analizza la firma di ogni messaggio a Metal (`dispatchThreadgroups`, `setBytes`, `setComputePipelineState`): l'83% dei blocchi di `cargo test`, assente nel prodotto;
- il resto (meno dell'1%): liste di `Arc` che tengono vivi bind group e pipeline nel command buffer, il command buffer stesso.

Nostro ed evitabile: niente. Nessun buffer, bind group o pass creato a passo (`Solver::encode` registra soltanto; la pass è una a passo); i 24 blocchi di `encode_step` sono la crescita amortizzata del `Vec` dei comandi della pass e lo staging di `write_buffer`, dentro wgpu. Nessuna modifica a `mou-sim`, quindi nessun confronto con `gpu/sim_abito_fall`. L'unica leva è il numero di dispatch (la stessa del costo fisso in Chrome): si tocca solo con un benchmark, fuori da questa correzione.

La revisione contava "circa 706 blocchi a passo": è la misura in release (727 a frame a velocità 1). In `cargo test` sono 3 967 a frame a velocità 1, per la verifica delle firme di objc2.

Soglia (D101): `FALL_FRAME_BLOCKS` in `crates/mou-core/tests/app_cloth_no_alloc.rs`, solo su Metal, frame dell'abito che cade a velocità 2: 7 990 con `debug_assertions`, 1 400 senza (misura più 2%). Un dispatch in più a sotto-passo sono circa 60 dispatch a frame: +380 blocchi in debug, +60 in release, oltre la soglia in entrambe.

## Da T14, 2026-12-06 — il proptest rosso `a_heap_of_tetrahedra`: aveva torto l'oracolo

**Causa.** Il segno non c'entra (l'avvolgimento è esatto): è la distanza in `f32`. Il test voleva i bit di `+0` in ogni nodo che i predicati esatti dicono sulla pelle; il campo trova il piede di un nodo su una faccia dalle coordinate baricentriche in `f32` (Ericson 5.1.5: differenze di prodotti di quattro lunghezze, divise per (2A)²), e il piede cade sul piano ma spostato lungo la faccia di circa `f32::EPSILON · L · (L/h)²` (L lato più lungo, h altezza). Un nodo fuori dal piano ne vede solo il quadrato; un nodo **sulla** faccia lo tiene come distanza. Su una faccia lunga e sottile supera mezzo quanto (0,00018 mm) e il nodo vale uno o più quanti, con il segno della sua riga, invece di zero. Il test stesso concedeva 0,001 mm all'`f32` della distanza (`NODE_MM`), ma sulla pelle pretendeva zero esatto.

**Caso minimo** (`a_node_on_a_long_thin_face`, il mucchio del seme scritto a mano): faccia a = (−60, 63, 3), b = (−45, −15, 81), c = (−42, −12, 78) del quarto tetraedro, 111,3 mm × 3,54 mm; il nodo (−57, 48, 18) = a + 5/31 (b − a) + 1/31 (c − a), `orient3d` = 0, su nessun lato. Dei sei prodotti uno, 9585 · 9666 = 92 648 610, non sta in 24 bit: va = 125 552 invece di 125 550, somma 155 684 invece di 155 682, piede a 0,000275 mm = 0,75 quanti, arrotondato a un quanto (0,000366 mm, i bit `968884224`).

**Misure** (sonde a mano, non nel repo). 200 milioni di tetraedri come quelli del test, sui reticoli da 1,5, 3 e 6 mm: 128,6 milioni di nodi dentro una faccia, 4 581 non zero (1 su 28 000), 508 oltre 0,001 mm, 10 oltre `NODE_MM`, il peggiore 0,0998 mm su una faccia di 96,6 × 0,26 mm; 280,9 milioni su un lato o un vertice, tutti zero (lì il piede viene da una o due lunghezze). Rapporto piede / (`EPSILON · L · (L/h)²`): al più 0,95 sul reticolo e 1,32 fuori (800 milioni di punti), entrambi su facce compatte, dove sono centomillesimi di mm; al più 0,32 su facce lunghe almeno tre volte l'altezza. Mai sotto la distanza vera. Nel proptest: 60 nodi sulla pelle non zero su 4,35 milioni in un milione di mucchi (fino a 5 quanti, 27 negativi e 33 positivi), cioè circa lo 0,3% di probabilità di rosso a giro da 48 casi.

**Cosa cambia: solo il test e i commenti.** `tests/sdf.rs`: un nodo sulla pelle può valere al più i quanti di `foot_slip` della faccia su cui sta (`FOOT_ROUNDING` = 2 volte `EPSILON · L⁵ / (2A)²`, il doppio del peggiore misurato; la minore se sta su più facce), mai `−0`, segno libero; dove quello scarto è sotto mezzo quanto (lati, vertici, facce non sottili: `L · (L/h)²` sotto 770 mm) resta lo zero esatto di prima. I nodi fuori dalla pelle sono controllati come prima. Il controllo è la funzione `check_heap`, usata dal proptest e dal caso a mano. `src/sdf.rs`: solo commenti (il limite della distanza su facce sottili; "un nodo a distanza zero è +0"). Nessuna regola del campo cambia, quindi nessuna decisione.

**Corpi veri.** Alle nove taglie la faccia più sottile è lunga 20,8 volte l'altezza (42–52 facce su 26 756 oltre 10), e `EPSILON · L · (L/h)²` vale al più 0,00073 mm: due quanti, e solo per un nodo più vicino di così a quella faccia. Sui 1 005 corpi casuali (pesi oltre i cursori) la peggiore è 366 volte, unità 0,41 mm: con il rapporto misurato sulle facce sottili (0,24–0,32) fino a circa 0,1 mm in più, mai in meno, su un nodo entro 0,1 mm da una scheggia. Niente che la collisione veda (spessore 2 mm, errore tra i nodi fino a 3 mm).

**Resta.** Un nodo non sulla pelle ma più vicino del piede a una scheggia estrema può superare `NODE_MM` nel proptest: mai visto in 100 000 mucchi con il controllo nuovo né nel milione della sonda (peggiore 0,0010 mm fuori reticolo). Oltre L/h = 100 il piede in `f32` non vale più (visti 14 mm su un triangolo casuale): `DEGENERATE_SIN2` tratta da segmento solo sotto un seno di 10⁻⁵. Se un giorno servisse, la cura è l'altezza sul piano al posto del piede nella regione della faccia: cambia i byte dei corpi, va fatta con golden e benchmark.
