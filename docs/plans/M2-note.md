# M2 — Note di passaggio tra i task

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Indicazioni lasciate da un task a quelli che vengono dopo. Ogni autore legge la sezione del proprio task
prima di cominciare. Le scelte vere e proprie sono in `docs/DECISIONS.md`.

## Da T00 (preparazione, 3a93202)
- `mou-mesh`: `default = ["body", "cut"]`, `cut = ["dep:spade"]`. Un solo lato:
  `cargo test -p mou-mesh --no-default-features --features cut,test-util` (taglio),
  `--features body` (zone).
- `bench`: per i prefissi `cut/`, `pattern/`, `io/` lo script non controlla ancora che il benchmark esista;
  alla chiusura di tappa aggiungere i prefissi alla regex e a `BENCH_TARGETS` in `scripts/checks/bench.mjs`.
- `crates/mou-pattern/benches/pattern.rs` ha un `main` vuoto: va sostituito dal primo benchmark vero.

## Per T08 (renderer dei pezzi) — da T07 (shader, 3193f94)
- `wgpu::include_wgsl!("shaders/pieces.wgsl")`, entry point `vs_main` e `fs_main`; bind group 0,
  binding 0 = `Globals` (192 byte), visibilità `VERTEX_FRAGMENT`.
- Tre vertex buffer separati, step Vertex: location 0 posizione `Float32x3` (stride 16), location 1 normale
  `Float32x3` (stride 16), location 2 colore `Unorm8x4` (stride 4, alfa **non** premoltiplicato: premoltiplica
  lo shader).
- Pipeline: `PREMULTIPLIED_ALPHA_BLENDING`, profondità `GreaterEqual` **senza scrittura**, nessun culling
  necessario (lo shader usa `front_facing`).
- Il bias sposta il punto verso l'occhio di `0.5 * line_bias_mm` (al più metà della distanza): cambia solo la
  profondità.
- Test di riferimento: `crates/mou-render/tests/shaders.rs` (pipeline di prova con i tre buffer).

## Per T14 (LSCM) — da T01 (prova nel WASM, 738a1ec, f2a103b)
- `faer` 0.24.4 sparsa e `spade` 2.15.1 compilano per wasm32; bundle da 853 a 938 KB gzip.
- API `faer` che funzionano: `faer::sparse::{SparseColMat, Triplet}`,
  `SparseColMat::<usize, f64>::try_new_from_triplets(n, n, &[Triplet::new(r, c, v)])`;
  `faer::sparse::linalg::solvers::SymbolicLlt::try_new(a.symbolic(), Side::Lower)`;
  `Llt::try_new_with_symbolic(symbolic, a.as_ref(), Side::Lower)`; `llt.solve(&Mat<f64>)` (trait
  `faer::linalg::solvers::Solve`). La matrice si legge con `.as_ref()`, non `.rb()`. Il simbolico si riusa
  tra più soluzioni (ARAP).
- Da togliere in T14: `mou-pattern/src/flatten/probe.rs`, `mou-mesh/src/cut/probe.rs`, `probe_t01()` in
  `mou-wasm/src/lib.rs` e le due dipendenze temporanee in `crates/mou-wasm/Cargo.toml`.

## Per T04, T05, T10 (taglio) — da T03 (verso canonico, 75194f8)
- Ogni tratto geodetico tra due nodi si risolve dal nodo con chiave minore al maggiore (chiave sul `PathPoint`:
  vertice < spigolo < faccia; id; parametri) e si inverte sul posto: stessi punti bit per bit nei due versi.
  Vale per le curve tese e per le spline a due nodi. Una spline [A, B, C] e la [C, B, A] non sono garantite uguali.
- `length_mm` nei due versi può differire negli ultimi bit (1e-12 mm): mai `==` sulle lunghezze.
- Il tratto di una linea si chiede all'evaluator: `solver().shortest_path(a, b)` da solo non è simmetrico.
- Un punto su spigolo riscritto dalla faccia gemella (`PathPoint::on_face`) può spostarsi di un ulp: non
  convertire i nodi tra facce prima di confrontarli bit per bit.

## Per T05, T10 e "braccia nascoste" — da T02 (zone del corpo, a39af5d, f1a0e5f)
- `mou_mesh::body::zones` (non riesportato da `body/mod.rs`): `FaceZone(u8)` con `NONE` (tronco e gambe),
  `HEAD`, `HAND`, `FOOT`, `ARM`, `NOT_WEARABLE`, `ALL`; `is_wearable()`, `intersects()`, `union()`,
  `of_faces(&[FaceZone], facce) -> FaceZone`. `BodyAsset.zones: Vec<FaceZone>`, una per faccia del corpo.
- Asset in formato v2 (chunk `ZONE`); un file v1 è rifiutato. Hash della topologia invariato.
- T05: ogni triangolo della mesh tagliata eredita la zona della faccia madre; le linee passano ovunque.
- T10: `NotWearable` = `!FaceZone::of_faces(&asset.zones, facce madri della regione).is_wearable()`. Le facce
  attraversate dal limite restano vestibili: una linea esattamente su girocollo, giro o polso chiude un pezzo valido.
- Limite: il collo sopra `NeckBase` è `HEAD`, quindi un collo alto sopra l'anello è `NotWearable` (lo stesso per
  un polsino oltre il polso). Se serve, si sposta la ricetta della testa e si rigenera l'asset.
- Braccia nascoste: maschera `FaceZone::ARM.union(FaceZone::HAND)` con `intersects`.
- PNG: `target/mou-body/zones-{front,left,back}.png`.

## Per T09, T10, T11 — da T06 (pezzi nel documento, bfe6c0f, cb919e8)
- `PieceId(u32)` con `color()` / `color_linear()` (`PIECE_PALETTE[id % 10]`); `Pieces` (SoA per id): `iter`, `get`,
  `at`, `index`, `ids`, `seeds`, `max_id`, `check_invariants`. `Document.pieces` con `serde(default)`.
- Edit: `AddPiece { id, seed, name: Box<String> }` (porta il nome perché l'inverso di `RemovePiece` sia esatto;
  `Edit` resta a 32 byte, bloccato da un `const`), `RemovePiece { id }`, `SetPieceName { id, name }`
  (`MergeKey::PieceName`, fusa per gesto). `Dirty::PIECES`. `EditLabel::{AddPiece, RemovePiece, RenamePiece}`.
- Protocollo: `Mode::Pieces`; dalla UI `Command::Edit` accetta solo `setPieceName` (chiusa da `endGesture`);
  `addPiece`/`removePiece` dalla UI sono `malformed`: li fa lo strumento (T10) con `Engine::new_piece_id()` e
  `Engine::apply_line_edit` (controlla anche la faccia del seme).
- Stato: `UiUpdate.pieces: Option<PiecesView>`; `PiecesView::refresh(&Pieces, |id| (PieceStatus, area_mm2)) -> bool`;
  `PieceView { id, name, color, status, area_mm2 }`; `PieceStatus` = `ok`, `waiting`, `{"type":"twin","of":n}`,
  `notWearable`, `notDisk`. `CurveView.problem: Option<CurveProblem>` (`SelfContact`, `Overlap`, `Unsplittable`).
  `SelectionView::Piece { id }`, `HoverKind::{Region, Piece}`. Rifiuto nuovo `RejectReason::InvalidName`.
- Lasciato a T10: `CurveView.problem` è sempre `null`; tutti i pezzi escono `waiting`; `DeleteSelection` su un pezzo
  selezionato non fa nulla.
- T11: la modalità Pezzi non è ancora nella barra; `strings.ts`, `store.ts`, `fakeClient.ts`, `linesLogic.ts` hanno
  già il minimo per compilare con i tipi nuovi.
- `core/undo_redo` +4–7% (16,8–17,5 ns, budget 1 µs), causa non trovata: da ricontrollare alla chiusura di tappa.

## Per T10 e T12 — da T11 (web modalità Pezzi, b0fae41, 225bb27)
- Componenti: `PiecesBar`, `PieceChips`, `LineProblem`, `piecesLogic.ts`. Testi di stati e avvisi in `piecesLogic.ts`.
- Manca dal protocollo un comando per selezionare un pezzo dalla UI: toccare una pastiglia non fa nulla. T10 lo
  aggiunge (stesso schema della selezione di una curva) e T12 collega la pastiglia.
- `deleteSelection` su un pezzo selezionato deve diventare `RemovePiece` (T10): il pulsante "Elimina pezzo" c'è già.
- Gli avvisi delle linee (`CurveView.problem`) si vedono solo nel pannello Pezzi.
- `fakeClient` ha `setPieces()` e `setLines()` per iniettare pezzi e problemi nei test.
- L'e2e con il core vero (linea chiusa, tocco, pezzo nella lista, annulla) è di T12.

## Per T10 — da T08 (renderer dei pezzi, 2840710)
- `mou_render::PieceBuffers { positions, normals, colors, indices, index_count }`: un solo flusso di vertici per
  tutti i pezzi; posizioni e normali con passo 16 (`Vec3A`), colori `[u8; 4]` per vertice, lineari con alfa dritto.
- `PieceBuffers::create(device, vertex_capacity, index_capacity)`; `write(&mut self, queue, positions, normals,
  colors, indices)` riscrive sul posto e aggiorna `index_count`; `upload(device, queue, …)`.
- `Renderer::set_pieces(Option<PieceBuffers>)`: metodo obbligatorio del trait, da richiamare solo quando cambia un
  buffer o il conteggio. Ordine nella passata `main`: corpo, pezzi, linee.
- Esempio `snapshot`: formato `MOUSCENE2` con i pezzi (`MOUSCENE1` si legge ancora).

## Per T05 e T10 — da T04 (sovrapposizione delle curve, fca6969)
- `mou_mesh::cut`: `CutCurve<'a> { key: u32, path: &'a SurfacePath }`, `CutWorkspace::new()` (T05 aggiunge il suo
  campo in `mod.rs`), `overlay(topo, curves, ws, out: &mut Overlay)` (non legge le posizioni).
- `OverlayArc { a, b, curve, segment }`. `Overlay`: `defects() -> &[(u32, CurveDefect)]`, `node_count()`,
  `path_node_count()`, `node_points()`, `node_uv(topo, node, face) -> Option<DVec2>`, `find_node(topo, &PathPoint)`,
  `faces()`, `face_arcs(FaceId)`, `edges()`, `edge_nodes(EdgeId) -> Range<u32>`, `edge_arcs(EdgeId)`, `arc_count()`.
  `point_uv(topo, &PathPoint, face)`. `SurfacePath::check_simple(&self, topo, ws) -> Result<(), CurveDefect>`.
- `CurveDefect`: `Invalid { point }`, `SelfContact { point }`, `Overlap { other, point }`, `Unsplittable { face }`
  (quattro varianti; al più un difetto per curva).
- Garanzia: nelle coordinate di `node_uv` due archi di una faccia si toccano solo a un nodo comune, quindi i
  vincoli di `spade` entrano sempre. **T05 triangola con `node_uv`, non con `node_points`** (per i nodi d'incrocio
  il `PathPoint` è solo l'arrotondamento a f32, buono per le posizioni).
- Uno spigolo con nodi va diviso in entrambe le facce, anche dove nessuna curva entra. Le code corte restano archi
  (`TAIL_MIN_MM` è di T05). Possibili triangoli di area zero in 3D.
- Fuori: quasi-sovrapposizioni (schegge, non `Overlap`); incroci più vicini di un f64 → `Unsplittable`.
- Bench: `cut/overlay_bodice` 37,7 µs, modulo `benches/cut/overlay.rs` del target `body` di `mou-mesh` (agganciato
  da `benches/body.rs`); linee del corpetto di prova in `benches/cut/bodice.rs`. Alla chiusura di tappa (T12):
  riga `cut: ['mou-mesh','body']` in `BENCH_TARGETS` di `scripts/checks/bench.mjs` e prefisso `cut` nella regex.

## Per T10 e T12 — da T09 (capi di riferimento, a157d37, a325479)
- `tests/golden/{gonna,corpetto}/project.json`; ricetta `crates/mou-core/examples/make_golden.rs`; si rigenerano con
  `cargo run -p mou-core --release --example make_golden [-- --png target/t09]`, identici byte per byte.
- Gonna: 7 linee, 39 nodi, pezzi "Davanti" e "Dietro" (semi a x=70, y=860). Corpetto: 9 linee, 45 nodi, giro manica
  chiuso, semi a x=60, y=1250. Nessun difetto di `check_simple`/`overlay` alle taglie 38, 44, 54.
- Il motore non ha un'API per caricare un `Document`: nei test e nei benchmark
  `#[path = "../examples/make_golden.rs"] mod make_golden;` e `make_golden::replay(&mut Engine::new(), &doc)`.
- Difetti a vista da decidere con l'utente (non bloccano la tappa A): fianco `SideL` 45–50 mm dietro la metà del
  fianco in vita (alla 44 vita davanti 215 mm, dietro 145); alla 54 la linea dei fianchi sopra il punto più pieno
  dei glutei e il centro davanti che scende nell'ombelico.

## Per T10 — correzione di `CurveScene::update` (3925a02)
- Il ciclo saltava una curva vecchia su due dopo un cambio di corpo (bug della M1-T22, trovato da T09). Ora ogni
  `update` passa le curve una volta sola dal cursore; se il tetto interrompe, riparte dalla prima rimasta fuori.
- Garanzia di `curves_pending()`: senza orologio vale 0 dopo un solo `update`; con l'orologio, senza nuove
  modifiche, arriva a 0 in al più tanti `update` quante sono le curve vecchie. A 0 ogni percorso è identico bit
  per bit a quello calcolato da zero. Test in `crates/mou-core/tests/scene_curves.rs`.

## Per T10 e T13 — da T05 (mesh tagliata e regioni, 3b4f6cd…a9fc921)
- `mou_mesh::cut::cut(base, pos, overlay, ws, out: &mut CutMesh) -> Result<(), CutError>`.
- `CutMesh`: `topo`, `origin: Vec<PathPoint>` (i primi sono i vertici del corpo, stesso indice), `parent: Vec<FaceId>`
  (faccia madre: zona = `asset.zones[parent[f]]`), `region: Vec<u32>`, `region_count`, `arcs: Vec<CutArc>`,
  `arc_halfedges`. `region_at(SurfacePoint) -> Option<u32>` (esatto), `face_at`, `region_faces(r) -> &[FaceId]`,
  `children(FaceId) -> Range<u32>`, `arc_at(HalfEdgeId) -> Option<ArcSide { arc, edge, forward }>`, `is_cut(h)`,
  `arc_edges(arc)`, `CutArc { curve, edges, sides: [sinistra, destra], length_mm, ignored }`,
  `positions(base, pos, out)`, `TAIL_MIN_MM = 10.0`, `CutWorkspace::cut_stats()`.
- `CutError` (la mesh resta vuota): `Mismatch`, `Unsplittable { curve, face }`, `Face { face }`, `Topology(..)`,
  `NotSameSurface`. Su `Unsplittable` il giro "segna la curva difettosa, toglila e ritaglia" spetta a T10.
- Le regioni non dipendono dalle posizioni: se cambia solo il corpo basta `positions()`; `ignored` e `length_mm`
  restano quelli della taglia del taglio. Le code corte (< 10 mm) si tolgono a giri.
- Tempi sul corpo: overlay + taglio 1,59 ms (budget di tappa 16, obiettivo 6). Allocazioni: overlay 0; taglio 208
  blocchi da 16 byte dentro `spade` (scostamento 8 del piano); nostro codice zero.
- Chiusura di tappa (T12): `cut/overlay_and_mesh_bodice` non ha voce in `benches/budgets.json`; `cut_props` dura 16 s.

## Per T12 e la tappa B — da T10 (scena dei pezzi e strumento, 684d23a…bcd0e27)
- In modalità Pezzi: hover illumina la regione, un tocco crea il pezzo (selezionato), tocco su un pezzo lo seleziona,
  testa/mani/piedi rifiutati (`RejectReason::NotWearable`), `deleteSelection` → `RemovePiece`, un annulla per gesto.
  `Command::SelectPiece { id }` collegato alla pastiglia.
- `NOT_WEARABLE_TOLERANCE_MM2 = 1000`: lo scollo del corpetto sfiora la testa per 0,9 mm² (precisa D33).
- Sovrapposizione e taglio partono solo se ci sono pezzi o è aperta la modalità Pezzi.
- `scene/cut_update` 1,96 ms. Zero allocazioni a riposo; nei frame che ritagliano solo quelle di `spade`.
- `benches/Cargo.toml` ha `glam` e `serde_json` (il benchmark include `make_golden.rs`).
- PNG: `target/t10/` (`make_golden --png` disegna in modalità Pezzi).
- Aperti: con un cursore di misura e dei pezzi si ritaglia a ogni frame (2 ms); il giro `Unsplittable` non ha un
  test che lo provochi; le linee difettose non lampeggiano sul corpo (D41); a ogni cambio di corpo `App` riscrive
  tutti e quattro i buffer dei pezzi.

## Per T13, T21 e la tappa B — coda della tappa A (revisione `docs/reviews/M2-a-1.md`)
- **Tratti comuni (cambia D31; `docs/DECISIONS.md`, "M2-A coda").** Un tratto tra due nodi lungo cui corrono più
  curve è **un arco solo**, della curva con chiave minore (la più vecchia), nel suo verso: nessun difetto, nessuna
  regione o triangolo dal tratto comune. Le sezioni "da T04" e "da T05" qui sopra valgono con questa correzione.
- Interfaccia additiva: `Overlay::shared_arcs()`, `Overlay::sharers(a, b)`, `CutMesh::arc_sharers(arco) ->
  &[ArcSharer { curve, forward }]`; `CutArc::curve` = chiave minore. Pince a V: il tratto comune è un arco con
  `sides` uguali (`ignored` sotto 10 mm, taglio interno sopra), le gambe sono archi propri.
- T21 (`EdgeKey`): il bordo è della linea più vecchia; "tutto il bordo lungo X" conta anche gli archi di cui X è
  condivisore.
- `CurveDefect::Overlap` ora va solo alla curva più giovane (curva senza un arco suo, o segmento in faccia su parte
  di un altro).
- `crates/mou-geodesic/src/retrace.rs`: ogni tratto dritto tra due ancore è riscritto dall'ancora con chiave minore
  (stessi punti bit per bit in ogni linea e verso).
- m1: lo schema fisso usa la diagonale di Delaunay; stessa `CutMesh` dalle due vie (golden: 0 facce diverse).
- `CutWorkspace::refuse_curves(&[u32])` dietro `test-util` (attiva nelle dev-dependencies di `mou-core`).
- **Per chi appiattisce (T13–T15):** nei golden (36 pezzi, 24.099 triangoli) nessun triangolo di area zero, ma un
  triangolo su dieci ha un angolo sotto 1° (minimo 0,0035°, lati fino a 1,3 µm): posizioni in f64 e cotangenti
  limitate. Linee quasi tangenti possono lasciare regioni di 10⁻⁵ mm².
- Core: `PieceScene::mesh()` è il taglio dei percorsi correnti oppure `None`; soglia non vestibile = oltre 2500 mm²
  o il 5% dell'area del pezzo; linee difettose in rosso sul corpo, comando `selectCurve`; `PieceScene::warnings()`.
- Test nuovi: `crates/mou-core/tests/cut_traced.rs` (linee tracciate, 2 s), proptest
  `the_incremental_scene_is_that_of_a_new_engine` in `tests/tool_edit.rs`.
- Aperti: test del giro `Unsplittable` nel core; un benchmark per il ripasso di una linea tesa (`retrace`); e2e con
  una linea difettosa vera; segno sul corpo per le code oltre 10 mm (m5).

## Per T18 e T19 — da T17 (protocollo della vista Cartamodello, 986334b)
- `Mode::Pattern` (`"pattern"`, sul corpo come Corpo; non ancora nella barra). `PatternView { revision, tableMm, pieces }`
  (solo i pezzi `ok`, per id). `PatternPieceView { id, atMm, stale, issue: FlattenIssueKind|null, stretchPct,
  outline: Span, edges }`. `PatternEdgeView { curve, kind: PatternEdgeKind, span, lenMm }` (`lenMm` = lunghezza della
  polilinea disegnata e stampata). `Span { offset, count }` in punti. `PatternEdgeKind`: `seam`, `dart`, `free`.
  `FlattenIssueKind`: `flipped`, `overlap`, `edgeOff` (T18 li traduce dai tipi di `mou-pattern`).
- `Float32Array`: coppie `x,y` in mm, x a destra, y in basso; ogni pezzo nel suo riferimento (origine in alto a
  sinistra del suo ingombro, drittofilo verticale), sul tavolo in `atMm + p`. `outline` chiuso (ultimo punto = primo),
  antiorario sul tavolo; `count` 0 = pezzo non ancora steso. Gli `edges` sono tratti consecutivi del contorno che
  condividono gli estremi, almeno 2 punti ciascuno.
- Validità: `MouApp.patternGeometry()` dà una copia nuova (nessuna allocazione in Rust); il client la prende solo
  quando cambia `pattern.revision`; `CoreClient.getPatternGeometry()` restituisce un oggetto nuovo a ogni revisione
  (chiave di memo). Il core vero spedisce una sezione vuota finché non c'è T18.
- `FakeClient.showSampleTable()` (davanti e dietro di una gonna 265×600 mm), `setPattern(view, geometry)`, `sampleTable()`.
- Test del giro di esclusione: `crates/mou-core/src/scene/pieces_rounds.rs` (ebb3734), nessun bug.

## Per T18 e T20 — da T19 (web vista Cartamodello, da02856, b67eb6a)
- Componenti: `PatternTable`, `PatternPiece`, `SplitView`, `patternLogic.ts`, `input/tablePanZoom.ts`.
- Un pezzo con `outline.count` < 3 non viene disegnato; servono `tableMm` coerente, `issue` e `stale` valorizzati,
  un oggetto nuovo da `getPatternGeometry()` a ogni `revision`; il colore viene dalla sezione `pieces`.
- La resa grafica con pezzi veri non è stata guardata in un browser: T20 fa uno screenshot e lo guarda.
- Costruzione dei path per 20 pezzi da 500 punti: 1,5 ms (senza la riconciliazione del DOM).

## Linea del fianco e linea dei fianchi (f4be588; `docs/DECISIONS.md`, "M2 — linea del fianco")
- `SideL/R`: dall'ascella, per vita e fianchi dove arco davanti = arco dietro, poi a piombo fino al ginocchio. Mezza
  vita davanti/dietro alla 44: 179/181 mm (prima 215/145). Di lato è una S morbida, non una verticale.
- Linea dei fianchi a metà del tratto di massima sporgenza dei glutei; la misura "fianchi" del neutro passa da 903,7
  a 914,2 mm (il fitting cambia: a parità di misure il corpo è un po' più magro). Asset e capi golden rigenerati.
- Fragile: `crates/mou-core/tests/princess.rs` passa con 0,04 px di margine sull'aggancio a corpo intero (il punto
  fianco della vita ora è a 7 px dal punto vita sotto il seno): da rendere robusto (`core`).
- PNG: `target/fianco/`.

## Per T14–T16, T18, T21 — da T13 (mesh del pezzo e bordo, 0407b1c; dettagli in `docs/DECISIONS.md`, "M2-T13")
- `mou_pattern::piece::extract(cut, region, ws: &mut PieceWorkspace, out: &mut PieceMesh) -> Result<(), PieceError>`
  (solo combinatoria). `PieceMesh { topo, source, points, parent, rim, rim_arcs: Vec<RimArc>, sharers }`.
  `RimArc { arc, curve, reversed, rim: Range<u32>, kind: RimKind, sharers }`; `RimKind { Seam { region }, Dart, Free }`.
  Metodi: `positions(base, body, &mut Vec<DVec3>)`, `arc_length(i, &[DVec3])`, `arc_length_2d(i, &[DVec2])`,
  `arc_vertices(i)`, `arc_curves(i)`, `runs_along(i, curve)`, `dart_mate(i)`, `same_shape(&other)`.
  `PieceError { NoRegion, NotDisk { boundaries, euler, slits }, SlitOnly, Mismatch, Topology(..) }`.
- Le lunghezze si misurano sempre con `arc_length` sulle posizioni di `positions()` (f64, corpo corrente). Sui golden
  i due lati di ogni cucitura davanti–dietro e i due labbri di ogni pince hanno lunghezza identica al bit in 3D.
- Pince: due tratti `Dart` con lo stesso `arc` e `reversed` opposto (`dart_mate`); apice = un vertice, bocca e punti
  intermedi = due vertici con la stessa posizione 3D (non unire per posizione). Sul corpo un bordo libero è
  `Seam { region }` con regione che non è un pezzo: lo decidono T18/T21.
- **Il pezzo non è la stessa mesh a un'altra taglia** (`same_shape` falso tra 44 e 54): la partenza a caldo vale solo
  mentre le curve sono `stale`. `same_shape` è il confronto di D39 e non guarda `rim_arcs`.
- Schegge: 3–8% dei triangoli sotto 1°, angolo minimo 0,0039°, spigolo minimo 0,69 µm. Golden: 430–954 triangoli per pezzo.
- `pattern/piece_extract` 166 µs su 4.266 triangoli; zero allocazioni a regime. Test golden in
  `crates/mou-core/tests/piece_golden.rs` (mou-pattern non può dipendere da mou-core).

## Per T15, T16, T18 — da T14 (LSCM, 62223a9; dettagli in `docs/DECISIONS.md`, "M2-T14")
- `mou_pattern::flatten::lscm(mesh: &PieceMesh, pos: &[DVec3], ws: &mut FlattenWorkspace, uv: &mut Vec<DVec2>)
  -> Result<(), FlattenError>`; `FlattenWorkspace::{new, forget, lscm_stats, conformal_nnz}`; `FlattenError { Empty,
  Mismatch, NonFinite, Degenerate, Solve(..), NotFinite, Mirrored }`. Con un errore `uv` resta vuoto.
- Per ARAP: `sparse::SpdSystem` (`start/push/end_column/analyse/values_mut/column_start/factorize/solve(rhs, ≤ 2
  colonne)`, senza allocare a struttura riusata), `FlattenWorkspace::higher_of`, `distortion::stretch(p, q)`, pesi per
  triangolo da `lscm::opposite_edges` con `MIN_SHAPE = 1e-6` (limitare i cotangenti uno a uno rompe la definitezza).
- Uscita LSCM: primo vertice fissato nell'origine, secondo sull'asse x, area = area 3D, facce antiorarie; **non**
  orientata al drittofilo (tocca a T15).
- Sui golden LSCM lascia 2–18% di errore d'area e fino a 27 mm di scarto sui bordi e tra i labbri di una pince.
- Il controllo dei ribaltamenti che blocca la stampa deve ignorare le schegge (altezza sotto 1e-3 mm o peso per area).
- Tempi: `pattern/flatten_5k` 3,3 ms (2,0 a struttura riusata); davanti golden 0,37 ms. Allocazioni: 7 blocchi per un
  pezzo con triangoli nuovi, zero per lo stesso pezzo su altre posizioni.
- `pattern/flatten_bodice_front` usa il corpetto di prova di `mou-mesh` (569 triangoli), non il golden: il crate
  `benches/` non dipende da `mou-pattern` (T20 può spostarlo lì).
- Prova T01 tolta; bundle 942 KB gzip; `faer` rientra nel bundle quando T18 chiama l'appiattimento dal motore.
- **E2E rossi da f4be588** (`apps/web/e2e/lines.spec.ts:60` e `:72`, princesse con la penna: aggancio su "Vita, lato
  sinistro" invece di "vita"): in correzione (`core`).

## Per T16, T18, T21 — da T15 (ARAP, bordi veri, controlli; 0e4f94f…e67307e; `docs/DECISIONS.md`, "M2-T15")
- `mou_pattern::flatten::FlattenJob::{new, start(&PieceMesh, &[DVec3], warm: Option<&[DVec2]>), restart(mesh, pos),
  advance(max_iters) -> bool, is_done, flat() -> &FlatPiece, stats(), workspace()}`.
- `FlatPiece { uv, sigma: Vec<[f32;2]>, arc_len: Vec<[f64;2]>, stretch: f32, stretch_face: u32, issue }`; `clone_from`
  non alloca. `FlattenIssue { Flipped{faces, face}, Overlap, EdgeOff{arc, mm}, Strained{face, stretch} }`,
  `blocks_print()` vero solo per `Flipped` e `Overlap`. **`Strained` ("qui serve una pince") manca in
  `FlattenIssueKind` del protocollo: T18 lo aggiunge** (tipi TS e testo in `apps/web/src/ui/patternLogic.ts`).
- `start` lascia in `flat()` un'anteprima già orientata; `advance(n)` fa al più n passi, l'ultimo chiude i bordi,
  orienta e controlla; prima della fine `sigma` è vuoto, `stretch` 0, `issue` `None`. Stessi byte comunque si spezzino
  i passi. Partenza a caldo solo a mesh identica.
- **`uv` in mm con y in alto** (T16/T18 ribaltano y per lo schermo: il protocollo vuole y in basso e contorno
  antiorario sul tavolo), facce antiorarie, baricentro nell'origine, drittofilo = verticale media del corpo (D35).
- Bordi: ogni `RimArc` in piano ha la lunghezza 3D (scarto ≤ 7·10⁻⁴ mm sui golden; labbri delle pince ≤ 0,08 mm;
  cuciture davanti–dietro ≤ 8·10⁻⁵ mm). I labbri di una pince non si incrociano (legati dove si incrocerebbero).
- Soglie: `STRAIN_LIMIT` 5% sui 4 cm² più tirati, `SLIVER_HEIGHT_MM` 0,05, `OVERLAP_SLACK_MM` 0,05, `MAX_ITERATIONS` 100.
- Tempi: gonna 1,0–1,3 ms a pezzo, corpetto 1,7–3,1 ms; `pattern/flatten_5k` 14,7 ms su 20. Allocazioni: zero a mesh
  uguale, 14 blocchi dentro `faer` per un pezzo con triangoli nuovi.
- Limiti: convergenza piatta (vertici interni a 0,2–2,3 mm dal minimo, bordi esatti comunque); il centro davanti del
  corpetto esce inclinato di circa 11° rispetto al drittofilo (D35: da decidere quando si disegna il drittofilo, T26).
- Sui golden di T09 10 pezzi su 12 escono `Strained` (corpetto davanti 16–20%): i capi di riferimento vanno
  ritoccati con pince in più (in corso).

## Per T18, T21, T22, T28 — da T16 (contorno e tavolo, be3552e, cb85514; `docs/DECISIONS.md`, "M2-T16")
- `mou_pattern::outline::outline(mesh, flat, ws: &mut OutlineWorkspace, out: &mut PatternPiece)`;
  `sheet::table(pieces: &[&PatternPiece], gap_mm, out: &mut Vec<DVec2>) -> DVec2` (misura del tavolo), `table_columns(n)`.
- `PatternPiece { points, rim_at, edges, bbox, grain, label_at, label_room_mm, contact, welds }`;
  `PatternEdge { arc, curve, kind, line, len_mm }` (uno per `RimArc`, stesso indice); `Contact { None, Welded, Crossing }`.
- **y si ribalta in `outline`**: `PatternPiece` è in mm, x a destra, y in basso, origine nell'angolo in alto a sinistra
  dell'ingombro. T18 copia i punti così come sono. Contorno chiuso (ultimo = primo), antiorario sul tavolo
  (`signed_area()` negativa); ogni `line` comprende i due estremi; tratti consecutivi.
- `len_mm` = lunghezza della polilinea restituita (al più 0,04 mm persi per tratto, nessun punto oltre 0,2 mm).
- Pince: i labbri tengono gli stessi punti; le bocche chiuse sono saldate (punti identici al bit, elencati in `welds`).
  `Contact::None` = poligono semplice; `Welded` = si tocca solo nei punti saldati; `Crossing` = nessuna promessa.
- Tavolo: griglia per righe nell'ordine dato, 4 colonne fino a 8 pezzi; nessun pezzo cambia cella mentre si trascina.
- `pattern/outline` 69 µs (budget 1 ms). Zero allocazioni a regime.

## Capi di riferimento con più pince (b1d7e0e; `docs/DECISIONS.md`, "M2 — pince dei capi di riferimento")
- Gonna: una pince davanti (130 mm, a 3/4 tra centro davanti e fianco) e una dietro (170 mm). Corpetto: davanti due
  pince verso il punto seno (vita e fianco, ferme a 15 mm), dietro due (vita e spalla); 11 linee; fianco e spalla
  sono divisi dal nodo della pince (quattro tratti di cucitura).
- Stiramento 38/44/54 dopo: gonna davanti 4,1/4,3/9,4, dietro 4,0/4,0/5,5; corpetto davanti 14,0/10,6/14,4, dietro
  7,3/6,3/8,5. Restano `Strained` 8 pezzi su 12: **le pince non bastano**, è il limite delle linee "seconda pelle"
  (la pelle entra in rientranze che una tela scavalca). Deciso: dopo la tappa B si aggiunge la "forma sartoriale"
  (superficie a ponte sulle rientranze) e si ritara l'avviso distinguendo tessuto che tira da tessuto in più.
- Fragile: una pince legata dove il corpo è cavo può dare `Overlap` oltre `OVERLAP_SLACK_MM` (visto alle taglie 48 e
  50 con la ricetta vecchia). Immagini in `target/pince/` (sul corpo e in piano).

## Forma sartoriale (piano `docs/plans/M2-forma.md`; `docs/DECISIONS.md`, "M2-F01", "M2-F02", "M2-F03")
- **F01 (338106c):** `mou_mesh::body::{FormStencil::new(&BodyAsset), FormWorkspace::default(), apply_form(&stencil,
  skin, amount, &mut ws, out) -> FormStats { max_lift_mm, lifted, folded_mm2 }}`; anche `apply_form_with_radius`,
  `FormStencil::weight(VertexId)`. Sezioni del corpo corrente (scostamento da D43), dima legata in vita, piena dalla
  linea dei fianchi e nulla a cavallo + 40 mm. `body/form` 0,274 ms, `body/form_stencil` 1,10 ms. Sollevamento massimo
  23–38 mm (solco dei glutei fino alla 46, tra i seni dalla 48). Immagini `target/forma/`.
  Aperti: agli estremi dei cursori (seno che pende) la forma entra 6–8 mm nel lobo (`folded_mm2` fino a 6250); la
  forma può entrare nel braccio che pende accanto. Misura ripetibile:
  `cargo test -p mou-core --test form_probe -- --ignored --nocapture`.
- **La forma da sola non basta (rischio R1):** "tira" del corpetto davanti 10,3/7,9/9,6 → 9,6/6,9/7,4% (soglia 4%);
  resta l'anello attorno al punto seno tra le punte delle pince. Ripiego in corso: "tira" lungo i fili, sbieco libero.
- **F02 (8f332fc):** `FlatPiece { tight, tight_face, loose, loose_face }`, `FlattenIssue::{Tight { face, short },
  Loose { face, slack }}`, `TIGHT_LIMIT` 0,04, `LOOSE_LIMIT` 0,10, `STRAIN_PATCH_MM2` 2500; media pesata sui 25 cm²
  peggiori (non il quantile di D45).
- **F03 (f66d245, 8523710):** `AvatarSpec.form` in [0,1] (default 1, anche per i documenti senza il campo),
  `Edit::SetForm { amount }`, `{type:"setForm", amount}`, `AvatarView.form`; protocollo `FlattenIssueKind::{tight,
  loose}`, `PatternPieceView.{tightPct, loosePct}`. Resta da passare `doc.avatar.form` a `BodyScene::update` (F04).
- **F05 (83854a8):** interruttore "Manichino" nel pannello Corpo, testi di avviso e nota, legenda dei bordi.
- **F04 (bae7bc1…bee85c4; `docs/DECISIONS.md`, "M2-F04"):** la superficie di lavoro di `BodyScene` è la forma: linee,
  aggancio, taglio, pezzi, appiattimento e tinta ci lavorano sopra; a `form = 0` tutto è identico bit per bit a
  prima. **Si disegna la forma, non la pelle** (ripiego R7, `drawn_body` in `app.rs`): con la pelle sotto le linee
  restavano sospese. Misure e taglie invariate al bit. `scene/body_update` 0,793 ms (budget 2). Zero allocazioni.
  `flatten_golden` misura ancora sulla pelle (`form = 0`) e `make_golden` mette i punti sulla pelle: da spostare
  sulla forma in F06b. Tinta: blu (tira) 1–8%, rosso (avanza) 3–20%.
- **F06a (dd8cf83; "M2-F06a"):** "tira" lungo i fili (`distortion::weave`, `checks::weave_tight`/`weave_loose`,
  `SHEAR_LIMIT_DEG` 10) misurato sull'interno di ARAP **non regge la taratura** (golden peggiore sulla forma 8,42%,
  controprova senza pince 16,55%): soglie e avviso invariati. In corso: esperimento con la curvatura residua del pezzo
  (difetti angolari dei vertici interni su finestre mobili, formula di Hazzidakis: una tela regge circa 4·γ).

## Per T22, T23, T25, T29 — da T21 (cuciture e tacche, 6ef080b…5f4eb7a; `docs/DECISIONS.md`, "M2-T21")
- `mou_pattern::seams::seams(pieces: &[SeamInput<'_>], out: &mut SeamTable)`; `SeamInput { id, region, mesh, outline }`.
- `SeamTable { seams, runs, notches }`: `seam_of(piece, edge)`, `label_of(piece, edge)`, `notches_of(piece)`, `worst()`.
  `Seam { arc, curve, kind: Join | Dart, sides: [SeamSide; 2], label, len_mm: [f64; 2], run }`, `diff_mm()`, `fit()`;
  `SeamSide { piece, edge, reversed }` (lato 0 = pezzo a sinistra della linea, nel suo verso). `SeamRun { curve, seams,
  len_mm }`. `SeamFit { Matched, Off { mm }, Unmeasured }`, `SEAM_TOL_MM = 0.5`. `letters(label)` (A…Z, AA…).
- `Notch { seam, piece, edge, s_mm, from_start_mm, at, dir, kind: Along | Split, mate }`. `Along`: a coppie ogni
  100 mm, stessa frazione sui due lati; una pince senza tacche ne ha una coppia a metà labbro. `Split`: al nodo dove
  un lato è diviso e l'altro no. Mai a meno di 15 mm da un estremo, un angolo oltre 30° o un punto saldato.
- Lettere: una per arco del taglio, ordinate per (id maggiore dei due pezzi, linea, posto): un pezzo nuovo non le cambia.
- **Vincolo:** deve restare un `PatternEdge` per `RimArc`, stesso indice; l'orlo allungato allunga `line` e `len_mm`
  del bordo vicino, non aggiunge bordi.
- Golden: gonna 3 cuciture, corpetto 8; differenze massime davanti–dietro 0,006 mm, labbri 0,092 mm (gonna 38 davanti,
  sul limite di 0,1 del test `seams_golden.rs`), tacche 0,072 mm. `pattern/seams` 4,8 µs.
- Aperto: le gambe di una pince a V sono cuciture solo se il cuneo è un pezzo.
- **F06 (4719824, d679f40; "M2-F06", "M2 — indicazione tira a due livelli"):** `TIGHT_NOTE` 0,04, `TIGHT_LIMIT` 0,12;
  `FlattenIssue::Snug` (nota) tra le due, `Tight` (avviso) sopra; capi golden tracciati sulla forma: nessun `Tight`,
  `Flipped`, `Overlap`, `EdgeOff` alle nove taglie; controprove in `flatten_golden.rs`. La pince davanti della gonna
  alla 38 ha i labbri a 0,098 mm (limite 0,1 nei test). La chiave di protocollo `snug` e il testo sono in corso.

## Per T22, T23, T25, T26 — da T24 (bordi nel documento e protocollo C, a39d7f2…ecba990; "M2-T24")
- Documento: `Document.edges: Edges` con `allowances` per `EdgeKey { piece, curve }` (default 10 mm, 0–50) e `drops`
  per linea (0–1500); `Document.mirrored` (pezzi "taglia 2"). Si salvano solo i valori non di default; gli orfani
  restano dormienti. Lettura: `edges.allowance(EdgeKey)`, `edges.drop(curve)`; i labbri delle pince hanno margine 0;
  il margine si legge con la `curve` del tratto (la linea più vecchia).
- Edit: `SetEdgeAllowance { edge, mm: Option<f64> }`, `SetCurveDrop { curve, mm }` (fusi per gesto, `Dirty::EDGES`),
  `SetPieceCopies { id, copies }`. `Command::PatternPointer { phase, gesture, atMm, target }` solo in Cartamodello,
  `PatternTarget` = `none | piece | edge | margin`; margine a passi di 1 mm, orlo a passi di 5 mm; `SelectionView::Edge`.
- Protocollo già riempito: `PatternEdgeView.allowanceMm/dropMm`, `PatternPieceView.grain/copies`, `PieceView.copies`.
  Da riempire in T25: `PatternPieceView.cutLine`, `notches`, `PatternView.seams` (`SeamView { label, kind, sides,
  diffMm }`). T25 deve anche rifare la disposizione del tavolo sull'ingombro della linea di taglio (oggi 15 mm tra i
  pezzi) e decidere l'origine del riferimento del pezzo (la linea di taglio ha coordinate negative).
- `fakeClient`: gonna d'esempio con margini 15/30/10, linea di taglio, lettera A con tacche, drittofilo, dietro in
  coppia specchiata; risponde a `patternPointer` e agli edit dei bordi.

## Per T25 e T27 — da T26 (web cuciture e margini, 561689c…c5837d6) e dalla nota `snug` (1fa21b8)
- Sul tavolo: linea di taglio piena, linea di cucitura tratteggiata, fascia del margine trascinabile ("12 mm" accanto
  al dito), maniglia dell'orlo ("orlo +40 mm"), tacche, drittofilo, lettere sui bordi (ambra con "A · 3,2 mm" se i
  lati differiscono), riga del bordo selezionato, "Taglia 2, uno in specchio", legenda. `?tavolo=finto` monta il
  client finto con la gonna d'esempio; schermate in `out/prove/M2-c/schermate/`.
- Serve dal core (T25): `cutLine`, `notches`, `seams` riempiti; `tableMm` e disposizione che comprendono la linea di
  taglio (oggi i pezzi veri escono dal tavolo grigio); `lenMm` e `allowanceMm` aggiornati durante il trascinamento;
  **un indicatore "orlo" nel protocollo** (oggi la UI indovina: il bordo libero più basso e più largo che alto,
  `hemOf`); il protocollo non porta nomi dei bordi ("Fianco"): la riga dice "Cucitura A · 220 mm · margine 10 mm".
- Nota `snug` nel protocollo (`FlattenIssueKind::snug`): riga grigia "Qui il tessuto tira un poco (N%)…".
- Difetti lasciati: su telefono il tavolo ha mezza schermata e i nomi dei pezzi spariscono.

## Per T23, T25, T29 — da T22 (margini e linea di taglio, 690cbbd; `docs/DECISIONS.md`, "M2-T22")
- `mou_pattern::allowance::cut_line(piece: &PatternPiece, allowances: Allowances<'_>, ws: &mut AllowanceWorkspace,
  out: &mut CutLine) -> Result<(), AllowanceError>`; `Allowances { widths: &[f64], centre_x }` (una larghezza per
  `PatternEdge`, labbri ignorati, 0–100 mm); `centre_x(mesh, pos, piece)`.
- `CutLine { points, bbox, grain, darts: Vec<DartCap> }`: chiusa, stesso riferimento e verso del pezzo; **`bbox[0]` non
  è l'origine** (coordinate negative). `notch_marks(piece, widths, cut, notches, out: &mut Vec<NotchMark>)`,
  `NotchMark { notch, from, to, kind: Snip | Mark }`.
- Angoli: i margini si prolungano fino a incontrarsi; punta tagliata in squadra oltre 2,5 volte il margine più largo;
  tra margine largo e stretto la linea dello stretto prosegue dritta. Pince: cappuccio vero (piegata verso il centro
  se verticale, verso il basso se orizzontale); bocca saldata: nessun cappuccio.
- `AllowanceError { Empty, Widths, Malformed, Crossing, Pinched }` (`out` vuoto).
- `sheet::table` legge `PatternPiece::bbox`: per il tavolo con i margini serve una variante sugli ingombri di `CutLine` (T25).
- `pattern/allowance` 31 µs per quattro pezzi (budget 2 ms); `i_overlay` alloca 3–6 blocchi a pezzo. Immagini in
  `target/margini/`. Difetti minori visti: orlo non a specchio ai fianchi; scalino di 0,3–0,7 mm alle gambe delle pince.

## Per T25, T29 — da T23 (orlo allungato, e80739d, 94165b2; `docs/DECISIONS.md`, "M2-T23")
- `mou_pattern::hem::drop_hem(piece: &mut PatternPiece, free: &[bool], curve: u32, mm: f64, ws: &mut HemWorkspace)
  -> Result<HemDrop, HemError>`; `free_edges(piece, pieces: &[u32], out)` (`pieces` = regioni che sono pezzi);
  `hem_edges(piece, free, out)` (bordi allungabili: **l'indicatore "orlo" per la UI**, da chiedere al contorno non
  allungato); `prolonged_mm(piece, edge) -> [f64; 2]`; `copy_piece(from, to)` (il `Clone` derivato alloca);
  `contact_of(piece, ws)`.
- **Catena:** contorno → `copy_piece` + `free_edges` + `drop_hem` per ogni linea con allungamento > 0, in ordine di
  chiave → `seams` sui pezzi allungati → `centre_x`, `cut_line`, `notch_marks`. Stessi bordi e stessi indici.
- `HemDrop { hems, prolonged, darts, lone_lips }`, `is_none()` con pezzo identico a 0; `HemError { Edges, Malformed,
  Crossing }` a pezzo intatto (fianchi convergenti: il corpetto davanti alla 44 rifiuta oltre 745 mm).
- Nel pezzo allungato `bbox[0]` può non essere l'origine; `grain` e `label_at` restano dove erano. In `seams.rs` le
  tacche si contano da dove la cucitura iniziava sul corpo (`lead_mm`).
- `pattern/hem` 13,6 µs. Immagini `target/orlo/`.

## Per T27 e la stampa (T28–T30) — da T25 (scena: cuciture, margini, orlo; 9e051d7…6dcda1a; "M2-T25")
- Catena nella scena: orlo → cuciture → linea di taglio → tacche, ogni passo confronta i suoi ingressi; un margine
  rifà solo la linea di taglio del suo pezzo; nessuno dei due riappiattisce (`tests/scene_finish.rs`).
- Protocollo: `cutLine`, `notches` (due punti per tacca, esterno poi interno), `seams` (`diffMm` solo oltre
  `SEAM_TOL_MM`); nuovi `PatternEdgeView.hem` e `PatternPieceView.refused` (`hemCrossing{curve}`, `cutCrossing`,
  `cutPinched`).
- Origine del pezzo = angolo in alto a sinistra della linea di taglio; `sheet::table_boxes` (15 mm tra le linee di
  taglio); la disposizione resta ferma durante un trascinamento e si rifà al rilascio.
- Per la stampa: leggere `PatternScene::hemmed`, `cut_line`, `seams`, `seam_pieces`; le pince (`DartCap`) non sono nel
  protocollo. Il client finto ha ancora il vecchio riferimento con coordinate negative (la UI regge entrambi).
- `scene/margin_drag` 22,9 µs; `scene/pattern_update` 5,02 ms. Schermate in `out/prove/M2-c/schermate/`.
- Resta: su telefono il tavolo è piccolo e le lettere vicine si toccano.

## Per T29, T30 — da T28 (fogli e piastrelle, 7b518af…5dc75bd; `docs/DECISIONS.md`, "M2-T28")
- `mou_pattern::sheet::layout(pieces: &[PrintPiece], paper: Paper, ws: &mut SheetWorkspace, out: &mut Sheet)
  -> Result<(), SheetError>`. `PrintPiece { piece: &PatternPiece, cut_line: &CutLine, notches: &[NotchMark], name,
  mirrored_pair }`. `Sheet { paper, size_mm, at, pages: Vec<PageRect>, rows, cols }`; `PageRect { row, col, min, max }`
  (area stampabile nel piano, y in basso; i crocini vanno ai suoi angoli). `SheetError { NotFinite(i), TooLarge(i),
  TooManyPages }`. Il pezzo i è posto così che la sua linea di taglio copra `at[i] + cut_line.bbox`.
- `Paper { A4Tiled, A0 }` con `page_mm()`, `printable_mm()`, `step_mm()`, `border_mm()`, `overlap_mm()`; **senza serde**
  (T30 deve rispecchiare il tipo nel protocollo). A4: bordo 8 mm, area 194×281, passo 184×271, sovrapposizione 10 mm.
  A0: bordo 10 mm, area 821×1169. `TEST_SQUARE_MM = 100`: il quadrato di prova sta sulla pagina di copertina.
- A4: scaffali, striscia di 3–5 colonne (meno fogli stampati, a parità la più stretta); i fogli vuoti non si stampano
  ma `rows`/`cols` contano. A0: fogli impilati, un pezzo mai spezzato (`TooLarge` se non entra).
- Fogli: gonna con orlo a 400 mm 10/14/15 A4 e 1/2/2 A0 (38/44/54); corpetto 6/6/8 A4 e 1 A0.
- La scena non espone le tacche riportate (`marks` è privato in `scene/pattern.rs`): T30 deve renderle leggibili.
- `pattern/sheet` 34 µs. Immagini `target/fogli/`.

## Per T30, T31, T33 — da T29 (scrittura del PDF, aee7f28…6cbf5fe; `docs/DECISIONS.md`, "M2-T29")
- `mou_io::pdf::write_pdf(pieces: &[PrintPiece], seams: &SeamTable, sheet: &Sheet, meta: &PrintMeta, out: &mut Vec<u8>)
  -> Result<(), PdfError>`; `PrintMeta { title, size_label }`; `PdfError::LayoutMismatch`. `pieces[i]` = pezzo `i` della
  `SeamTable` (ordine di `seam_pieces()`).
- Copertina: titolo, taglia, carta, fogli, quadrato da 100 mm, schema di montaggio, come unire, elenco dei pezzi e delle
  cuciture. Fogli: taglio 0,35 mm, cucitura tratteggiata 0,2 mm, tacche, pince con cappuccio, drittofilo, nome e
  taglia, lettere, crocini, etichetta "A1 · foglio 1 di 6", frecce verso i vicini. Nessuna data: stessi byte.
- Pesi alla 44: corpetto A4 7 pagine 29 KB, A0 2 pagine; gonna A4 15 pagine 42 KB. `io/pdf_a4` 131 µs.
- Difetti lasciati: l'etichetta del foglio può toccare una linea di taglio; una lettera può cadere vicino a una tacca;
  l'elenco delle cuciture troppo lungo si tronca; i golden non segnano i pezzi "in specchio" (in correzione con T30).
- PDF di prova e pagine convertite in `target/pdf/` (`crates/mou-core/tests/pdf_golden.rs`).

## Per T31, T32, T33 — da T30 (comando di stampa, b04ae2e…5861ac6; `docs/DECISIONS.md`, "M2-T30")
- `previewPrint { paper: "a4"|"a0"|null }` (solo in Cartamodello; cambiare modalità la spegne; resta aggiornata nello
  stesso frame, ferma durante un trascinamento). `exportPdf { paper, title: string|null }` (`null` → "Cartamodello";
  valido in ogni modalità; porta a termine tutto ciò che è in sospeso).
- Evento `exportReady { bytes, pages, paper, size }` (`size` null = "Su misura"); `MouApp.takeExport(): Uint8Array`
  (una copia, poi libera); `CoreClient.takeExport()` dopo l'evento. Rifiuto `commandRejected { reason: "notPrintable",
  print }` con `noPieces`, `suspended{piece}`, `flipped`, `overlap`, `notFlattened`, `cutCrossing`, `cutPinched`,
  `tooLarge` (solo A0), `tooManyPages`. Non bloccano: `edgeOff`, `tight`, `snug`, `loose`, un orlo rifiutato.
- `PatternView.pages: PagesView|null = { paper, sizeMm, rows, cols, sheets: [{row,col,minMm,maxMm}], pieces: [{id,
  atMm}], blocked }`; `atMm` nel piano dei fogli, stesso riferimento del pezzo del tavolo.
- Capi golden: entrambi i pezzi "taglia 2, uno in specchio" (`"mirrored": [0, 1]`). Fogli A4: gonna (orlo 400)
  10/14/16, corpetto 6/6/8. T33 può riusare `ExportPdf` dal motore (`tests/export_pdf.rs`).
- `FakeClient` gestisce `previewPrint` e `exportPdf` (PDF finto); il gancio e2e ha `lastExport()` e `takeExport()`;
  la frase di `notPrintable` in `strings.ts` è provvisoria (T31 la traduce dal campo `print`).
- `scene/export_pdf` 134 µs; bundle WASM 1.273 KB gzip.

## Spline sulla forma (18000e9…874ee64; `docs/DECISIONS.md`, "M2 — spline sulla forma")
- Il ripiego della linea di prova alla 54 era la regola "normale concorde" di M1-T15 (normali dei due nodi oltre
  151°: spalla → ascella attraverso la radice del braccio), non un difetto della forma. Statistica nel tronco, linee
  con ripiego: 38 pelle 2,85% / forma 2,81%; 44 1,10% / 1,01%; 54 0,04% / 0,03%. Guardia del benchmark riformulata
  (linee dal punto seno, nodi a meno di 135°); test `crates/mou-geodesic/tests/curve_form.rs`.
- Miglioria possibile: tra due nodi che guardano da parti opposte la linea morbida resta tesa (seminare il tratto con
  il punto medio della geodetica).

## Chiusura della tappa D (T31, T32, T33) e casi aperti per la revisione di M2
- **T31 (e11d104, 15a68b3):** "Stampa" in Cartamodello (`PrintBar.tsx`): A4/A0, anteprima dei fogli sul tavolo, nome del
  capo, "Scarica il PDF" (`<capo>-<taglia>-<carta>.pdf`), frasi dei rifiuti; desktop: `on_download` salva in Download
  (" (2)" se esiste), evento `mou:saved`. Non verificato: il download vero dentro la webview di Tauri.
- **T32 (1acef46, 0f76bbd):** `crates/mou-core/tests/golden.rs`, `tests/golden/*/expected.json` (si rigenerano solo con
  `MOU_GOLDEN_UPDATE=1 cargo test -p mou-core --test golden`), passo `golden` vero ("2 garments x 3 sizes, worst seam
  0,10 mm"). Cuciture: gonna 3, corpetto 8; differenza massima 0,098 mm (pince davanti della gonna alla 38).
- **T33 (af589da, b6f6de0):** `cargo run -p mou-core --release --example export_pattern -- <gonna|corpetto> [--size N]
  [--measures …] [--out DIR]`; PDF alla 44 in `out/prove/M2/`; guida `docs/prova-tela-M2.md`. `--measures` non provato.
- **Test `cut_traced` (3a7d392; "M2 — tratto condiviso tra linee morbide"):** era l'oracolo; due geodetiche quasi
  coincidenti ai due lati di un vertice convesso lasciano una lente sottile (regione vera che nessuno sceglie: per il
  pezzo attorno è un foro a fessura), circa un ventaglio su mille.
- **Per la revisione:** centro davanti e dietro senza indicazione nel PDF (mezzo capo: la simmetria è M3); nome del
  pezzo tagliato dal bordo del foglio; etichetta del foglio vicina ai crocini; copertina minuscola in A0; frasi di
  `suspended`, `notFlattened`, `cutCrossing`, `cutPinched` da rileggere; barra di stampa non vista su telefono.
