# M1 — Note di passaggio tra i task

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Indicazioni lasciate da un task a quelli che vengono dopo. Ogni autore legge la sezione del proprio task
prima di cominciare. Le scelte vere e proprie sono in `docs/DECISIONS.md`; qui c'è solo ciò che serve
per lavorare.

## Per T08 (BVH), T10 (asset del corpo), T11 (geodetiche)
- Da T01 (`mou-math`): baricentriche sempre `[wa, wb, wc]` nell'ordine degli argomenti; `(u, v)` di un
  `SurfacePoint` sono `wb, wc`. `ray_triangle` è a tenuta (Woop, Benthin, Wald) e **a due facce**: chi
  vuole solo le facce frontali confronta la normale. `closest_point_on_triangle` dà zeri esatti su vertici
  e spigoli; triangoli più sottili di 1:1e5 sono trattati come segmenti.
- Da T05 (`crates/mou-mesh`, commit c6e1a61; scelte in `docs/DECISIONS.md`, sezione M1-T05):
  - Le baricentriche `[wa, wb, wc]` di `mou-math` diventano `SurfacePoint::new(face, [w[1], w[2]])`, che
    canonicalizza; `new` restituisce `None` oltre `BARY_SNAP` fuori dal triangolo: va gestito.
  - Triangoli: `topo.triangles()` oppure `topo.face_positions(f, pos)` (non va in panic). Gli accessor di
    `Topology` per id vanno in panic su un id non suo, come un indice di slice; `position`, `positions`,
    `length`, `location` sono totali (NaN su dati non validi).
  - Forme di prova (feature `test-util`): `shapes::icosphere(shapes::ICOSPHERE_BODY_SUBDIV)` = 27.380
    triangoli, 13.692 vertici, raggio 350 mm (la "sfera da circa 27 mila triangoli" dei benchmark).
    `icosphere(subdiv)` divide ogni spigolo in `subdiv` segmenti.

- Da T08 (BVH, commit 8ed606f): `Bvh::build(topo, pos)`, `refit`, `raycast(topo, pos, ray, t_max)`,
  `closest_point(topo, pos, p, max_dist, accept)`. La BVH non tiene riferimenti: a ogni chiamata passa la
  stessa `Topology` e le posizioni dell'ultimo refit. `raycast` è **a due facce**: `RayHit.front_facing` dice
  il lato. `RayHit.point` e `ClosestHit.point` sono già canonici, pronti per `PathPoint::from_surface_point`;
  su spigoli e vertici vince la faccia di id minore. Risultati identici bit per bit alla ricerca esaustiva.
  Misure sull'icosfera: build 2,9 ms, refit 76 µs, pick 0,14 µs, closest 0,26 µs.

### Solo T10
- Da T08: una faccia con vertici non finiti resta non colpibile fino a un refit valido, e i triangoli
  degeneri sono di fatto invisibili ai raggi: verifica nell'asset che non ce ne siano. `bvh.depth()` e
  `bvh.bounds()` servono come diagnostica (sulla sfera profondità ≤ 24).

### Solo T10
- `Topology::from_triangles(vertex_count, &tris)` conserva l'ordine di facce e angoli; `topo.triangles()` e
  `topo.indices()` ridanno l'ingresso, così `quad_of_face` resta allineato e codifica/decodifica sono
  identiche.
- Un vertice non usato da nessuna faccia è un errore (`IsolatedVertex { vertex }`): dopo il taglio a
  0–13379 compatta i vertici se serve. Gli errori dicono dove sta il difetto (solo il primo, nell'ordine
  facce, spigoli, vertici). `check_invariants()` dopo la decodifica costa circa 1 ms.

### Solo T11
- `EdgeId` non è denso: vale quanto il minore dei due half-edge gemelli. Gli array per spigolo vanno
  dimensionati con `topo.halfedge_count()`.
- Il `t` di `PathPoint::Edge` va dall'origine alla destinazione di `edge.halfedge()`
  (`topo.edge_vertices(e)`). Da un half-edge `h` con parametro `s`: `t = s` se `topo.edge(h).halfedge() == h`,
  altrimenti `1 − s`.
- Per Dijkstra usa `topo.neighbors(v)`: `outgoing(v)` su un vertice di bordo salta l'ultimo spigolo, che ha
  solo l'half-edge entrante.
- Estremi: `PathPoint::from_surface_point(topo, sp)` dà già `Vertex`, `Edge` o `Face`. Srotolamento:
  `point.on_face(topo, f)` e `PathPoint::common_face(topo, a, b)`.
- `validate` rifiuta un `Face(sp)` su lato o vertice e un `Edge` con `t` fuori da (0, 1): emetti gli
  attraversamenti vicini agli estremi come `Vertex`. Con estremi coincidenti il percorso valido ha un
  punto solo (i duplicati consecutivi sono un errore).

### Per T15, T18, T20, T25 e la M2, da T11 (geodetiche, commit 223605c)
- `GeodesicSolver::new(topo)` alloca tutto (circa 1,5 MB per il corpo): uno per topologia, posizioni passate a
  ogni chiamata; `shortest_path(topo, pos, a, b, out)` sovrascrive `out`, che comincia con
  `PathPoint::from_surface_point(topo, a)` e finisce con quello di `b`: per concatenare salta il primo punto
  del tratto successivo. Gestisci `MeshMismatch`. Span `tracing` `geodesic` (trace).
- Campioni vicini (stessa faccia o adiacenti) costano meno di 1 µs. Da `a` a `b` e da `b` ad `a` possono uscire
  percorsi diversi di pochi micron. `check_straight` non ha senso su una spline.
- È il percorso più breve nella classe di quello iniziale, non sempre il minimo globale; tetto 512 passate,
  oltre il percorso è valido con `straight = false`.
- I punti `Edge` hanno `t` in `[CROSSING_SNAP, 1 − CROSSING_SNAP]` e `on_face` li ridà sullo stesso spigolo da
  entrambe le facce (T18).
- Sul corpo vero: 0,05–0,34 ms in media, massimo 0,8 ms (T25: aspettati 0,1–0,4 ms su `real/geodesic_*`).
- M2: circa cinque punti `Vertex` per percorso di un metro (le geodetiche piegano ai vertici a sella): il
  taglio del ventaglio è il caso normale.

### Per T15 e la M2
- Da T08: per la "normale concorde" (D19) usa la chiusura `accept(FaceId)` di `closest_point`; passa sempre un
  `max_dist` ragionevole (il costo cresce con la distanza dalla superficie); misura la distanza su
  `ClosestHit.position`, perché `point.position()` può differire dello snap canonico.
- La curva chiusa di D20 ripete il nodo, il `SurfacePath` chiuso no.
- I punti `Edge` si valutano lungo lo spigolo, quindi i due pezzi separati da una curva vedono lo stesso
  attraversamento, in `f64`.

### Proptest
- Le strategie a intervallo di float di proptest 1.12 (per esempio `0.01_f64..0.99`) hanno fatto scattare
  due volte, su milioni di campioni, una `debug_assert` interna (`float_samplers.rs`). Se un proptest
  fallisce in modo sporadico con quel messaggio, la causa è lì: costruisci gli intervalli da interi.

## Per T12 (camera)
- In glam 0.34 la proiezione è `glam::camera::rh::proj::directx::perspective_infinite_reverse` e la vista
  `glam::camera::rh::view::look_at_mat4`; i vecchi `Mat4::perspective_infinite_reverse_rh` e `look_at_rh`
  non esistono più. `mou-math` ha già `perspective_reverse_z`, `pixel_ray`, `project_to_px`.
- Il piano vicino della camera deve stare **sopra 1 mm**: lo shader delle linee taglia i segmenti a
  `w ≥ 1 mm` (T03).
- Da T09: collega i bracci oggi senza effetto in `Engine::execute`: `cameraOrbit`, `cameraPan`,
  `cameraZoom` (`factor` è già garantito finito e > 0) e `cameraView`. Per il trascinamento con `role`
  orbit o pan il ciclo `down`/`up`/`cancel` sta in `Engine::pointer`; la fase `move` è vuota e tocca a T12.
  La camera non viaggia verso la UI.

## Per T13 (UI web) e T16, T19
- Da T09:
  - Sostituisci la costante 8192 di `apps/web/src/ui/Viewport.tsx` con `system.maxTextureDimension2d`,
    ignorandolo quando vale 0.
  - Al rilascio di uno slider manda `endGesture`; su `pointercancel`, `lostpointercapture`, `blur` e
    pagina nascosta manda `cancelGesture`, oppure `pointer` con `phase: "cancel"` per i gesti del puntatore.
  - Per ogni `pointerdown` un id nuovo da `beginGesture()` del client.
  - Al massimo un `pointer` move e un `hover` per frame.
  - Modalità e stato del pulsante dei punti arrivano da `interaction.mode` e `anchors.enabled`.
  - Lo store richiede già le sezioni `lines`, `interaction`, `anchors`.
  - `Command::Edit` dalla UI accetta solo `setMeasurement`: le linee si creano con i comandi del puntatore.
- Da revisione M0 (n8): chiudi il gesto dello slider anche su `blur` e `pointercancel`.

### Solo T16 (pannello Corpo), da T13 (commit 4eb013b)
- Sostituisci `DiagnosticsPanel` in `apps/web/src/ui/Shell.tsx` (riga
  `error ?? (mode === 'body' ? <DiagnosticsPanel /> : null)`) e cancella il file.
- Riusa `SliderGesture` di `apps/web/src/input/slider.ts` con `useMemo`: chiama `change()` e aggiorna il
  valore locale solo se torna `true`; `release()` su `change`; `interrupt()` su `blur`, `pointercancel`,
  `lostpointercapture`, `visibilitychange` e `window blur`; `cancel()` su Esc; `resume()` su pointerdown e
  tasti non-Esc. Il pattern completo è nel vecchio `DiagnosticsPanel.tsx`; il test vitest della chiusura è
  in `slider.test.ts`.
- Undo, redo e l'interruttore dei tempi non sono più nel pannello. Gli e2e `smoke.spec.ts` e
  `shell.spec.ts` usano ancora `slider-waist`, `slider-waist-value` e `status-line`: aggiornali ai nuovi
  `data-testid`.
- Ci sono già `strings.measurement` e `describeEdit` (usa `strings.measurement[key]`). `highlightMeasurement`
  non è ancora collegato.

### Solo T19 (modalità Linee), da T13
- Aggiungi `LinesBar`, `SnapChip` e `Toasts` dentro `<div className="overlays">` in `Shell.tsx`: l'elemento
  ha `pointer-events: none`, i tuoi controlli impostano `pointer-events: auto` come `RotateStrip`.
  `RotateStrip` occupa il centro in basso (44 px + 12 px di margine): la barra contestuale va sopra.
- Stringhe pronte: `strings.curveKind` (spline = Morbida, geodesic = Tesa) e `strings.snap` (`node`, `curve`,
  `landmark[key]`, `refLine[key]`).
- Per gli id dei comandi (`setCurveKind`, `deleteSelection`) usa `client.beginGesture()`. Canc da tastiera
  è già in `input/keyboard.ts` e agisce se `interaction.selection` non è nullo.
- Il cursore per `interaction.hover` va impostato sul canvas (`.viewport-canvas`); `InputHub` non tocca
  `cursor`.
- `RejectReason` ed `events` arrivano da `client.onEvent`: a te il toast.
- `FakeClient.select()` e `setHistory()` servono ai test del tuo componente.
- Da T16: il messaggio di rifiuto del pannello Corpo (`data-testid="rejected"`) si può togliere quando arrivano i toast; il pannello Corpo è montato solo in modalità `body`.
- **Latenza di un frame sul `move`**: il `requestAnimationFrame` della UI gira dopo quello del core, quindi
  il movimento arriva al core al frame dopo. Rimedio: un gancio "prima del frame" in `CoreClient`/`wasmClient`
  che svuota la coda dei comandi coalescenti prima di `frame()`. Fallo qui se resta piccolo, altrimenti
  segnalalo.

## Da S1 (corpo a schermo, commit d2e658f) per T20 e T21
- T20: il corpo oggi vive in `App` (`load_base_body` in `crates/mou-core/src/app.rs`): spostalo in `BodyScene`;
  poi `App` riscrive i buffer con `BodyBuffers::write_vertices` quando cambia la revisione, senza richiamare
  `set_body`. `assets::base_body(id)` esiste già. Chiama `Engine::set_body_bounds` con `BodyScene::bounds()` a
  ogni cambio di misure (reinquadra solo se l'utente non ha mosso la camera). Lo zoom usa ancora
  `target_plane_point`. Normali: `mou_mesh::vertex_normals` in `crates/mou-mesh/src/normals.rs` (T17 la può
  sostituire).
- T21: camera già collegata (`update_input` in `app.rs`), ridisegno su `take_view_changed` già fatto, triangolo
  già tolto. Mancano `theme.rs` (luce provvisoria da davanti: la vista da dietro è troppo scura), `--size` di
  `headless`, `--taglia` e linee di riferimento di `snapshot` (in `crates/mou-core/examples/snapshot.rs`, che ha
  `--view`, `--out`, `--size`, `--orbit`, `--zoom`). Soglie di `app_no_alloc` oggi 74/51 blocchi (con/senza
  timer), 62 orbitando, 0 a riposo: rimisurale quando arrivano le linee.
- `App::new` usa scala 1 finché il primo `resize` non dà quella vera.

## Per T14 (riferimenti), da T10 (asset, commit 8a289dc)
- Sostituisci i segnaposto `BodyRefs` e `MeasureDefs` di `crates/mou-mesh/src/body/asset.rs`; in `format.rs`
  riempi `encode_refs`/`decode_refs` e `encode_measures`/`decode_measures` (`Reader`/`Writer` visibili nel
  modulo `body`), mantieni "una sola codifica" e aggiungi i controlli a `validate`. Aggiorna il test
  `versioned_asset_is_the_female_body_v1`, che oggi pretende `refs` e `measures` vuoti. L'hash della
  topologia (`0x078e57a6600d6b4b`) non deve cambiare.
- Il piano di simmetria `x = 0` taglia la superficie esattamente lungo 188 spigoli in un solo anello: centro
  davanti e centro dietro sono percorsi di soli punti `Vertex`.
- In `examples/build_body.rs` c'è `joint(&obj, &shape, "joint-l-shoulder")`: centri dei cubi delle giunture
  in mm, già nella forma femminile (`joint-{l,r}-{shoulder,elbow,hand,clavicle,scapula,upper-leg,knee,ankle}`,
  `joint-neck`, `joint-head`, `joint-pelvis`, `joint-spine-1..4`, `joint-ground`): dati CC0 di `base.obj`.
- Le sezioni orizzontali a quota fianchi incontrano anche avambracci e mani: restringi alla componente del
  tronco. Diagonale di un quad: angolo 2 della faccia `2q` e angolo 0 della faccia `2q + 1`.

## Per T17 (morph e fitting), da T14 (riferimenti, commit 70d5da1)
- Usa `MeasureKey` di `crates/mou-mesh/src/body/refs.rs`; `MeasureDefs::evaluate` è la valutazione di riferimento
  contro cui provare `Measurer`. `HullGirth` = inviluppo dei punti proiettati su (x, z); `Drop` = media delle quote
  dei punti della linea meno quota del punto; `Height` = `TopOfHead.y − Sole.y`. `Sole` è un vertice sotto
  l'avampiede sinistro: verifica che resti il più basso con i morph delle gambe.
- Le linee hanno solo punti `Vertex`/`Edge`; gomito e polso sono dentro una faccia: la base ridotta deve gestire
  1, 2 o 3 vertici per punto.
- Misure del neutro (mm): statura 1589,8; seno 841,3; sottoseno 703,7; vita 651,8; fianchi 903,7 (punto più
  sporgente dei glutei, ISO 8559-1); spalle 404,9; braccio 461,2 (corto per proporzione del modello); cavallo
  291,6. È quasi una 40.

## Per T17 (morph e fitting), da T10
- `MorphWeights` ha `TargetAxis::COUNT = 15` voci (indice `TargetAxis::index()`); `asset.targets[2·asse + lato]`
  oppure `asset.target(key)`; delta in mm.
- **Il suolo si sposta**: `UpperLegHeight` e `LowerLegHeight` muovono le piante (da +75 a −104 mm a peso
  pieno). Statura = massimo − minimo, e il corpo va rimesso a terra dopo il morph (da decidere con T20, nella
  catena D27 prima del refit). `Height` porta la statura da 1223 a 2312 mm a pesi ±1: scegli i limiti dei pesi
  di conseguenza. `Cup-incr` sposta fino a 92 mm. `NeckHeight`, `NapeToWaist`, `WaistToHip` cambiano anche la
  statura. Sostituisci la `vertex_normals` locale dell'esempio con quella di libreria.

## Per T20 (scena del corpo)
- Da T17 (morph e taglie, commit a4095a3): catena per asset: un `Fitter`, poi `fit(&[f64; 8], &mut MorphWeights)` →
  `apply_morph` (rimette già il corpo a terra) → `vertex_normals` → `bvh.refit`. `reached` =
  `|residual_mm| ≤ REACHED_TOLERANCE_MM`; una richiesta non finita dà residuo NaN. `ApplySize`: `SizeRow::of(size)` ed
  `entries()` per i cinque edit; `SizeRow::matching` per `AvatarView.size`. In `crates/mou-core/src/doc.rs`: valori
  iniziali taglia 42 (seno 880, sottoseno 760, vita 680, fianchi 940, spalle 390) con statura 1590, braccio 460,
  cavallo 290; intervalli (mm, griglia 5): statura 1450–1800, seno 760–1250, sottoseno 640–1100, vita 560–1050,
  fianchi 800–1300, spalle 350–470, braccio 400–560, cavallo 240–340 (non ogni combinazione è raggiungibile: lo dice
  il residuo). `reachable_ranges` costa circa 3 ms: solo nei test. Le funzioni non allocano a regime: coprile con il
  `no_alloc` di `mou-core`.
- Da T14: le chiavi dei riferimenti in `mou-mesh` hanno stessi nomi e ordine di `mou_core::refs` (`ALL`, `COUNT`,
  `index`, `code`, `from_code`). Polilinee: `asset.refs.line(key)` più `SurfacePath::positions`, chiusa se
  `key.is_closed()`; punti con `refs.landmark_position`. Evidenziazione di una misura: per i giri la linea nominata
  da `HullGirth`, per le spalle il percorso dentro `MeasureDef::PathLength`, per il braccio i tre punti della
  `Polyline`.
- Da T10: `include_bytes!("../../../assets/body/female-v1.moubody")` da `crates/mou-core/src/`, id
  `mou_mesh::body::BODY_FEMALE_V1`; `decode` valida già tutto. Lega il documento al corpo con `meta.body_id` e
  `meta.topology_hash`. Limiti del neutro per `ViewState::body_bounds`: x ±485,4, y 0–1589,8, z −91,4–292,0 mm.
  Da un fianco puro il primo colpo del raggio può essere l'avambraccio. L'asset pesa circa 0,5 MB gzip nel
  bundle WASM.
- Da T09:
  - Converti `mou_core::refs::{LandmarkKey, RefLineKey}` nelle chiavi di `mou-mesh`, con un test di
    allineamento (usa `ALL` e `COUNT`).
  - Riempi `actualMm`/`reached`, `sizes`/`size` e `applySize` (oggi provvisori), che deve rifiutare come
    `outOfRange` le taglie fuori tabella.
  - Verifica che `face` di un anchor esista e usa `offBody` dove serve.
  - Gli edit di linea si producono con `History::apply_labeled` dentro il motore, mai via `Command::Edit`.
  - L'allocatore degli id riparte da `max_node_id()`/`max_curve_id()` + 1 (spazi separati per nodi e curve).
  - Il punto naturale per collegarsi è dove `process()` aggiorna la sezione `avatar`.
- Da T16 (pannello Corpo): la UI legge `avatar.measurements[]` (`valueMm`, `minMm`, `maxMm`, `actualMm`,
  `reached`), `avatar.sizes` e `avatar.size`; le righe seguono l'ordine dell'array, che deve essere l'ordine
  di indice di `Measurement`. Gli slider sono su una griglia da 5 mm. `highlightMeasurement` arriva già al
  core a ogni cambio ma non ha ancora effetto sul disegno.
- Da T06: `SurfacePoint::new` deve accettare almeno gli anchor che il documento accetta, con la stessa
  regola in `f32` (`u, v ≥ 0`, `u + v ≤ 1`). Unire due nodi non adiacenti della stessa curva è rifiutato
  (`InvalidCurve`); se sono i due estremi, la curva si chiude.

- Da T08: `build` una volta al caricamento, poi `refit` dopo le posizioni nella catena D27; span `tracing`
  `bvh_refit` (trace) e `bvh_build` (debug). L'assenza di allocazioni va coperta da
  `crates/mou-core/tests/no_alloc.rs` quando la scena userà la BVH. Per il picking dall'esterno il primo colpo è
  frontale; se serve garantirlo controlla `front_facing`.
- Da T12 (camera, commit 82ec732):
  - Esponi un setter per `ViewState::body_bounds` (oggi `PROVISIONAL_BODY_BOUNDS`, 600 × 1700 × 340 mm,
    piedi a terra): basta assegnare il campo dentro `crates/mou-core/src/view.rs`.
  - In `ViewState::zoom` sostituisci l'ancora con il punto del corpo sotto il cursore (`camera.pixel_ray` e la
    BVH), tenendo `target_plane_point` come ripiego quando il cursore è fuori dal corpo.
  - Picking: `engine.camera().pixel_ray(px, engine.viewport().size_css())`, con `px` in px CSS dei comandi.

## Per T21 (avatar a schermo)
- Da T20 (commit 990a1a5): `App` riscrive già i buffer del corpo quando cambia la revisione. Restano `theme.rs`,
  `--size` di headless e le linee di riferimento nel PNG; `snapshot` ha già `--taglia`.
- Da T12: la camera non arriva ancora al renderer. In `App`: in `resize` chiama
  `engine.set_viewport(fisici / scala, scala)`; ridisegna quando `engine.take_view_changed()` è vero; riempi
  `FrameInput` con `view()`, `proj(engine.viewport().aspect())` ed `eye()`. `NEAR_MM = 10` rispetta già il
  vincolo dello shader delle linee. La proiezione dei punti di `anchors` usa `view()` e `proj()` con le
  dimensioni in px CSS di `viewport()`.
- Da T07:
  - Togliendo il triangolo sparisce il ramo `render_triangle` in `crates/mou-render/src/renderer.rs`: il
    disegno passa sempre dalla passata MSAA; senza corpo né linee resta la sola pulizia dello sfondo.
    `TrianglePass`, `TRIANGLE_*` e `create_triangle_positions` vanno via; `POSITION_STRIDE` e
    `POSITION_BUFFER_USAGES` vanno spostate (per esempio in `body.rs`) e restano esportate.
    `set_position_source` oggi alimenta solo il triangolo.
  - Le soglie di `crates/mou-core/tests/app_no_alloc.rs` saliranno a circa 78/55 blocchi (con/senza
    timer) a camera ferma e circa 89/66 orbitando: sono allocazioni interne di wgpu (allegato di
    profondità, risoluzione MSAA, `write_buffer` dell'uniforme). Rimisura e annota.
  - Buffer del corpo: `BodyBuffers::create(&device, vertici, indici)` poi `queue.write_buffer`, senza
    richiamare `set_body` finché la topologia non cambia.
  - `FrameInput.viewport_px` in pixel fisici, uguale alla dimensione del bersaglio; la larghezza delle
    linee usa `px_scale`. Colori e luce di default sono provvisori (li sostituisce `theme.rs`).

## Per T23 (strumento Linee)
- Da T12: in modalità Linee, quando un trascinamento parte dallo sfondo, chiama
  `self.view.drag_start(gesture, Some(DragKind::Orbit), at)` dopo l'hit test; `move`, `up` e `cancel` di quel
  trascinamento sono già gestiti. In modalità Corpo il ruolo `tool` orbita già (D26).

## Per T26 (E2E)
- Da T19: per toast e barra servono selezioni e rifiuti veri (gli e2e di oggi coprono solo l'assenza).
  `data-testid`: `lines-bar`, `ctx-kind`, `ctx-kind-spline`, `ctx-kind-geodesic`, `ctx-length`, `ctx-delete`,
  `snap-chip`, `toasts`, `toast`, `hint`. `canvas.style.cursor` si legge per verificare l'hover (nodo `grab`,
  linea `pointer`, corpo `crosshair`).
- Da T13: i test touch via CDP (`Input.dispatchTouchEvent`) in `apps/web/e2e/shell.spec.ts` funzionano in
  Chrome headless. Mouse e penna reali e tablet non sono provati. Gli e2e leggono lo stato dalla riga
  `dev-interaction` (visibile con `?dev=1`).
- Mappa dei gesti (D26 più scelte di T13, in `docs/DECISIONS.md`): in modalità Corpo ogni trascinamento a un
  puntatore invia `role: "orbit"`; in Linee il sinistro, la penna e un dito (finché non si è vista una penna)
  sono `tool`; Maiusc+sinistro e centrale pan; due dita pan più zoom.

## Da T15 (curve, commit 1d86832)
- T18: `node_index` parte da 0 e non decresce; due nodi nello stesso punto hanno lo stesso indice; in un percorso
  chiuso l'ultimo nodo coincidente con il primo ha indice `points.len()` (leggere modulo). `span_of_segment` =
  "ultimo `k` con `node_index[k] <= segment`". Un anello collassato sotto i tre punti esce aperto e torna al punto
  di partenza.
- T20 e T22: un `CurveEvaluator` per topologia (circa 1,8 MB); per le geodetiche singole usa
  `evaluator.solver()`. `nodes` elenca ogni nodo una volta: la curva chiusa del documento va passata senza l'ultimo
  nodo ripetuto, con `closed = true`. Converti il `CurveKind` del documento in `mou_geodesic::CurveKind`. Le
  `normals` devono essere quelle delle posizioni correnti e la BVH già rifittata. `evaluate` non alloca se `out`
  conserva la capacità; con un errore `out` resta vuoto. Il test con allocatore contatore tocca a `mou-core`.
- T25: `real/curve_spline_4` atteso tra 50 e 80 µs.

## Da T21 (tema, commit con "M1 theme") per T22
- Le linee di riferimento oggi passano da `App::refresh_reference_lines` (un `Vec<u8>` e un buffer a potenza di
  due) con `App::set_reference_lines(bool)`, spente di default: quando c'è il buffer vero delle linee, sostituisci
  quella funzione; `renderer.set_lines` è unico.
- Colori e larghezze in `crates/mou-core/src/theme.rs` (`INK`, `ACCENT`, `HOVER`, `REFERENCE`, `SNAP`,
  `REFERENCE_WIDTH_PX`, `LINE_BIAS_MM`), `theme::unorm(rgb, alpha)` per `Unorm8x4`. `mou-core` non ha `bytemuck`:
  `LineInstance` (32 B: a, larghezza, b, colore) va scritta a mano in byte.
- Soglie di `app_no_alloc` con linee accese e corpo trascinato non ancora misurate.
- E2E: se la porta 4173 è occupata da un `vite preview` dell'utente, usa la configurazione su porta alternativa in
  `target/t20-e2e/` invece di chiudere il server.

## Da T20 (scena del corpo) per T22 e T23
- T22: `engine.scene().body` dà `surface()`, `ref_line(key)`, `measure_line(key)` (polilinee con `closed`) e
  `revision()`; `engine.highlighted_measurement()` dice quale anello illuminare (oggi non disegnato). Il ricalcolo
  delle curve va dentro `Engine::update_graph`, dopo `sync_body`.
- T23: `Engine::apply_line_edit` controlla la faccia dell'ancoraggio e rifiuta con `invalidAnchor`;
  `new_node_id`/`new_curve_id` sono l'allocatore degli id; prima del picking chiama `sync_body`;
  `BodyScene::raycast(ray, t_max)` e `surface_point(anchor)` sono pronti.

## Da T18 (query sulle polilinee, commit 5ba4c2f) per T22 e T23
- `nearest_to_ray(points, closed, &ray) -> Option<PolylineHit { segment, s, ray_t, dist_mm }>`: distanza 3D
  raggio/polilinea (semiretta), non un colpo sulla mesh; `None` con meno di 2 punti o dati non finiti; a parità vince
  il segmento più basso; il segmento `n-1` è quello di chiusura. Calcolo in `f64`.
- `point_on_path(path, topo, segment, s) -> SurfacePoint`: canonico (vicino a spigoli si sposta fino a circa
  `4·BARY_SNAP·lunghezza_spigolo`), estremi esatti per `s` = 0 o 1, totale (indici e `s` fuori range vengono
  limitati).
- `span_of_segment(node_index, segment)`: ultimo `k` con `node_index[k] <= segment`; per una curva chiusa leggi
  l'indice modulo il numero di nodi.

## Da T23 (strumento Linee 1, commit 54b6af5) per T24
- Snap su nodi e curve dell'utente: metti `lines: false` in `tool_exclude` (`crates/mou-core/src/engine.rs`); `snap()`
  ordina già nodi, poi punti di riferimento, poi linee di riferimento e curve, poi superficie, e riempie
  `Snap.node`/`Snap.curve`.
- Unione e aggancio vanno in `Engine::tool_up` (rami Drawing e Moving). La piega va in `tool_move` sotto
  `Hit::Curve { id, segment, s }` (oggi diventa `Passive`): segmento e `s` sono già sulla polilinea, pronti per
  `span_of_segment` e `point_on_path`.
- `DeleteSelection` non ha ancora effetto (la barra mostra già "Elimina"/"Elimina punto"); `refresh_selection`
  toglie già selezione e hover di un id sparito.
- `hit_test` e `snap` ricevono anche `lines: &Lines`. `setCurveKind` dalla UI è accettato (gesto chiuso subito).
  Raggi in px CSS (nodo/curva/snap/trascinamento): mouse 8/6/8/3, penna 10/8/10/4, dito 22/16/18/8.
- `scene/pointer_hover` e `scene/curve_drag` non sono ancora nella baseline.

## Per T23 e T24, da T19 (modalità Linee, commit 76b553a, f8a4122)
- **Il pulsante Morbida/Tesa oggi viene rifiutato**: la barra invia `edit` con `setCurveKind` e un gesto nuovo,
  ma `Engine::edit` accetta dalla UI solo `setMeasurement` (`Malformed`). T23 deve accettare `setCurveKind`
  con gesto (unica eccezione a D23, perché non ha geometria da calcolare), oppure aggiungere un comando
  dedicato: in quel caso cambia solo `apps/web/src/ui/LinesBar.tsx`. Annota la scelta.
- `selection.kind` deve restare aggiornato dopo il cambio di tipo (la barra mostra quello come attivo);
  `lengthMm` e `stale` devono arrivare veri (la barra li mostra così come sono: `<= 0` come "—", `stale`
  come "circa").
- T24: la UI mostra solo il testo di `strings.rejectReason`; se aggiungi motivi a `RejectReason`, il
  typecheck obbliga ad aggiungere la stringa italiana in `apps/web/src/strings.ts`.

## Per T25 (benchmark sul corpo reale)
- Da T04: gli id in `benches/budgets.json` per il corpo reale sono `real/pick_ray`, `real/closest_point`,
  `real/bvh_refit`, `real/geodesic_{short,medium,long}`, `real/curve_spline_4`; il passo `bench` li cerca
  nel bench `body_real` di `mou-benches` e quelli `scene/*` nel bench `scene`.
