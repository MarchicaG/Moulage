# Note di lavoro — M6 AI

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Note tra i task di `docs/plans/M6.md` (`M6-Txx`). Decisioni del piano citate come M6-D1…M6-D13 finché non vanno in `docs/DECISIONS.md`.

## Decisioni dell'utente (2026-12-09)

- **U6:** la tappa A parte subito, prima delle prove in tela dell'MVP; i difetti trovati in tela hanno comunque la precedenza.
- **U1–U5:** non decise ("decido più avanti"). La tappa B non parte.

## Da M6-T01 (2026-12-09)

Abito monospalla, il primo capo non uguale sui due lati: ricetta `build_one_shoulder_with` in `crates/mou-core/examples/make_golden.rs`, golden `tests/golden/abito-monospalla/`, test `crates/mou-core/tests/one_shoulder.rs`.

**Decisione del coordinatore (reversibile):** la gonna è **mezza ruota** (primo ripiego di R1), come `gonna-ruota`. La ruota intera si cuce a tutte e nove le taglie (19 cuciture, peggiore 0,039 mm) ma nessun pezzo della gonna entra in un foglio A0: gonna davanti da 1402 mm (38) a 1563 mm (54) con orlo +500, contro 1169 stampabili, e A0 resta bloccato con `TooLarge`. Orlo allungato di **420 mm**: il più lungo, a passi di 10, che alla 54 entra ancora in A0 (gonna davanti 1154 mm; a 430 è bloccato). L'orlo è 460 mm sotto la vita. Gli altri ripieghi di R1 (dietro in due teli, un orlo per pezzo) restano nella ricetta come opzioni di `OneShoulder`, non usati.

### Ricetta

Specchio spento, manichino, taglia 44, agio 5 mm. Ogni pezzo è tracciato intero e tagliato una volta.

Linee, nell'ordine in cui sono tracciate:

1. Spalla: linea tesa dalla spallina a ShoulderL.
2. Giro manica sinistro: curva lungo ArmholeL da ShoulderL a UnderarmL.
3. Fianco sinistro: linea tesa lungo SideL, UnderarmL, bocca della pince di fianco, WaistSideL.
4. Fianco destro: lo stesso lungo SideR.
5. Vita: curva chiusa lungo Waist per otto punti: WaistFront, pince davanti sx, WaistSideL, pince dietro sx, WaistBack, pince dietro dx, WaistSideR, pince davanti dx.
6. Scollo davanti: curva spallina, punto di mezzo davanti, UnderarmR.
7. Scollo dietro: curva spallina, punto di mezzo dietro, UnderarmR.
8. Sei pince, linee tese dalla bocca alla punta: vita davanti sx e dx, fianco sx e dx, vita dietro sx e dx.
9. Pezzi "Davanti" e "Dietro" (semi sui centri).
10. Anello della gonna: curva chiusa per otto punti, 40 mm sotto gli otto punti della vita.
11. Fianchi della gonna: due linee tese da WaistSideL e WaistSideR al punto dell'anello sotto.
12. Pezzi "Gonna davanti" e "Gonna dietro".
13. Sull'anello: orlo allungato di 420 mm, ventaglio 90° (mezza ruota su due pezzi).

### Piazzamenti usati

I quattro tipi del piano sono bastati; non ne serve uno nuovo.

- **landmark:** ShoulderL, UnderarmL, UnderarmR, WaistFront, WaistSideL, WaistBack, WaistSideR, BustApexL, BustApexR. NeckSideL, NeckFront, NeckBack solo come appoggi di un `toward`.
- **onLine** (frazione di una linea di riferimento tra due landmark):
  - Waist a 0,5 tra WaistFront e WaistSideL, tra WaistSideL e WaistBack, tra WaistBack e WaistSideR, tra WaistSideR e WaistFront: le bocche delle quattro pince in vita.
  - SideL a 0,25 da UnderarmL a WaistSideL, SideR a 0,25 da UnderarmR a WaistSideR: le bocche delle due pince di fianco.
- **cross** (incrocio di due linee di riferimento): Hips con CenterFront, SideL, CenterBack, SideR. Servono solo come appoggi dei punti dell'anello.
- **toward** (lungo la linea tesa da un punto verso un altro):
  - spallina: frazione 0,3 da NeckSideL a ShoulderL;
  - punti di mezzo degli scolli: 70 mm da NeckFront verso WaistFront, 90 mm da NeckBack verso WaistBack;
  - scapole (appoggi delle pince dietro): frazione 0,5 da NeckBack a UnderarmL e a UnderarmR;
  - punte delle pince: dalla bocca verso il punto seno, ferme 15 mm prima; dalla bocca verso la scapola, ferme 80 mm prima;
  - appoggi sotto le pince in vita: frazione 0,5 tra due incroci vicini della linea dei fianchi;
  - otto punti dell'anello: 40 mm da ogni punto della vita verso il suo appoggio sulla linea dei fianchi;
  - semi: frazione 0,4 da WaistFront a NeckFront e da WaistBack a NeckBack (corpetto); 20 mm sotto WaistFront e WaistBack verso i fianchi (gonna).

Tre forme di `toward` sono servite: una frazione, una distanza in mm dall'inizio, una distanza in mm prima della fine.

### Due cose per T02 e T04

- **I due scolli hanno gli stessi estremi** (spallina e UnderarmR). A ognuno serve un punto di mezzo, altrimenti la regola `duplicate` li rifiuta come la stessa linea.
- **Una linea tracciata deve passare per i punti `onLine` dichiarati su di essa.** La vita passa per le quattro bocche delle pince e i fianchi per le due di fianco: una pince parte da un nodo della linea di bordo, e se la linea non ha quel nodo la pince non ha da dove partire.

### Misure alle nove taglie (mezza ruota, orlo +420)

- Tutte: `SizeState::Ok`, 19 cuciture, differenza stampata 0,0 mm, cucitura peggiore 0,039 mm (taglia 40; le altre sotto 0,01).
- Ventagli 90,00° ± 0,01 per pezzo, ruota 180,00° ± 0,01. Nessun pezzo rifiutato, nessun avviso, A4 e A0 non bloccati.
- Solo note: `snug` su Davanti (9,0–10,9 %) e Dietro (4,8–7,9 %).
- Fogli: A4 da 32 (38) a 43 (54); A0 3 a ogni taglia.
- Gonna davanti alla 54: 1154×489 mm, 15 mm sotto il limite di A0. Se il corpo o l'appiattimento cambiano di poco, è il primo numero che salta.

`following` in `make_golden.rs` ora srotola gli angoli attorno a una linea chiusa; gli otto golden di prima restano identici al byte (`golden_recipes`).

## Da M6-T02 (2026-12-09)

Vocabolario in `crates/mou-core/src/sketch.rs`, test in `crates/mou-core/tests/sketch_json.rs`, schema generato in `apps/web/src/generated/sketch.schema.json`, tipi TS `SketchProblem` e `DeclineReason` (con le chiavi che usano).

- **Forma del JSON.** Tutte le unioni sono oggetti con un campo `kind` (`at`, `along`, `toward` delle pince, `to` degli orli, le linee). Le linee sono `soft`/`taut` con `through`, oppure `trace` con `line`, `from`, `to` (entrambi `null` = tutto il riferimento). `piece` ha `id` al posto di `name`: è un identificatore, mai mostrato (M6-D11). `mirrored` è obbligatorio (bool). `hem.to` è `{kind: level, level: knee|midCalf|ankle|floor}` o `{kind: mm, mm}`; `wheel` è `null` per un orlo dritto. `cross.side` è `front|back`. `easeMm` è un intero in `{0, 5, 10, 20}` (unico `enum` numerico dello schema).
- **Id.** Un solo spazio di nomi per punti, linee e pezzi; 1–32 caratteri ASCII `[A-Za-z0-9_-]`. Solo id validi vengono ripetuti nei problemi: nessun testo libero del modello esce dal core.
- **Limiti nel core, non nello schema:** 40 punti, 24 linee, 8 pince, 8 pezzi; in più (miei) 24 orli (uno per linea), 16 centri (due per pezzo), 2–40 punti per linea, `toward` 1–1500 mm, `stopMm` 0–300, orlo 0–1500 mm (come `SetCurveDrop`), frazioni in [0, 1], risposta ≤ 64 KiB.
- **Regole statiche aggiunte:** un punto ripetuto di seguito in una linea, `toward` o pince da un punto a sé stesso e un `trace` con un solo estremo sono rifiutati; due orli sulla stessa linea e due impostazioni dello stesso centro di un pezzo sono `duplicate`. Due linee sono `duplicate` solo con **la stessa lista completa di punti** (anche letta al contrario; il tipo non conta): due linee che hanno solo gli estremi in comune vanno bene (i due scolli di T01). Un `trace` dello stesso anello da B ad A non è un doppione di A→B: è l'altro arco.
- **Per T04:** un `trace` passa per tutti i punti dello schizzo dichiarati sul suo riferimento tra i due estremi (`onLine` su di esso, `cross` con esso): non si elencano, li trova il motore, così una pince parte da una vita tracciata. I centri con `symmetric: false` non sono rifiutati qui: li rifiuta la verifica sul corpo. L'elenco dei piazzamenti di T01 si esprime tutto con questi tipi.
- **`parse_answer`** dà il primo problema; `parse_answer_all` tutti quelli della classe (al più 16), per il testo di riparazione di T05. `Malformed` porta riga e colonna e una chiave (`json`, `unknownField`, `unknownKey`, `missingField`, `wrongType`, `tooLong`, `noSketch`, `noReason`), ricavata dai messaggi standard di serde. Un campo nullable assente si legge come `null`.
- **Sottoinsieme dell'API (ipotesi prudente, da riverificare in T08).** Il test ammette solo `type`, `properties`, `required`, `additionalProperties: false`, `items`, `enum`, `const`, `anyOf`, `$ref` locali e `$defs` alla radice; niente `oneOf`, `format`, minimi/massimi, `pattern`, lunghezze; ogni proprietà è in `required` (gli assenti sono `null`); grafo dei `$ref` aciclico; al più 16 unioni (`anyOf` o lista di tipi; oggi 10), il limite di complessità che ricordo dalla documentazione; nessuna proprietà opzionale (il limite documentato è 24). Lo schema non ha `description`: le spiegazioni stanno nel prompt (T09), così i commenti Rust non arrivano al modello. L'uscita di schemars è ridotta a questo sottoinsieme nel test (`reduce`).
- **Dipendenza:** `schemars` 1.2.3 (MIT, con `dyn-clone`, `ref-cast`, `serde_derive_internals`: MIT/Apache), opzionale dietro la feature `schema` di mou-core, accesa solo dalla dev-dependency su sé stesso: non entra nel WASM né nel guscio.

## Da M6-T03 (2026-12-09)

Piazzamenti nel codice di prodotto, usati da `make_golden.rs`: i nove golden restano identici al byte (rigenerati e confrontati con `tests/golden/`, `golden_recipes` verde).

- **Dove.** `onLine` e `cross` in `crates/mou-mesh/src/body/place.rs` (`Placer::on_ref_line`, `Placer::crossing`, `Placer::best_on_line`, `Placer::along_line`): servono solo riferimenti e posizioni, quindi il crate più basso è mou-mesh (feature `body`). `toward` in `crates/mou-geodesic/src/place.rs` (`TautPlacer::point_along` con `Along::{FromStart, BeforeEnd, Fraction}`): serve la linea tesa, cioè `CurveEvaluator` di mou-geodesic, che dipende da mou-mesh e non il contrario. Il piano diceva tutto in mou-mesh: non si può senza un ciclo.
- **Tipi.** Tutto restituisce `Option<SurfacePoint>`; mou-core lo fa diventare `Anchor` con `scene::anchor`. `BodyScene::placer()` dà il `Placer` sulla superficie di lavoro: le posizioni di landmark e riferimenti stanno ora in `RefPoints` (mou-mesh), che `BodyScene` usa al posto dei suoi array (stessi numeri, stessa formula). `PathPoint::to_surface_point` e `PathPoint::lerp` (mou-mesh) sostituiscono `path_point_anchor` e `lerp_anchor`.
- **`on_ref_line` agli estremi.** Il punto è il punto della linea più vicino alla lunghezza d'arco cercata, come nei golden; in più concorrono i due landmark, così a `t = 0` e `t = 1` il risultato è esattamente il landmark anche quando sta tra due punti della linea (WaistSideL dista 2,5 mm dal punto più vicino della vita alla 38). Le frazioni dei golden (0,25 e 0,5) non cambiano. `waist_point` dei golden è ora `on_ref_line` sulla vita: stesso risultato.
- **Per T04: `cross` con una linea di fianco.** Usare sempre `Half::Any`: ai fianchi SideL/SideR stanno quasi sul piano che divide davanti e dietro (vedi sotto), e `front` o `back` danno, secondo la taglia, un campione fino a 7 mm accanto all'incrocio. La verifica deve ignorare `side` per gli incroci con SideL/SideR, o rifiutarlo lì.
- **Tempi** (`body/place_point`, budget 0,2 ms, `crates/mou-geodesic/benches/place.rs`): 10 µs in media sui 17 piazzamenti di T01 alla 44 sulla forma; i più lenti sono gli incroci con i fianchi (~30 µs, tutto l'anello è campionato; i box sulla linea bersaglio saltano i segmenti lontani senza cambiare il risultato, verificato da un test) e la linea tesa più lunga (~26 µs). Quaranta punti stanno sotto 2 ms.
- **Test:** `crates/mou-mesh/tests/body_place.rs` e `crates/mou-geodesic/tests/place_body.rs`, alle nove taglie e su corpi casuali con misure nel campo della tabella (proptest): trovati, sulla superficie e sulla linea, estremi uguali ai landmark, frazioni monotone, `toward` lungo quanto chiesto entro 0,1 mm, rifiuti fuori dalla linea.
- **Correzione (dopo la revisione del coordinatore): le metà davanti e dietro.** `Half` divideva al piano `z = 0`. Su un corpo con seno grande e vita piccola (proptest: misure 1590, 1131.9, 888.5, 653.5, 1056.4, 381.1, 460, 290) la vita dietro sta davanti a quel piano (`z = +2,3` mm al centro dietro): nella "metà dietro" non c'era il centro, e l'incrocio vita × CenterBack usciva 17 mm di lato (57 mm con sottoseno 680). Ora ogni linea si divide a metà della sua profondità (`Placer::split_z`: metà tra il punto più avanti e quello più indietro); `Half::contains(p, split)`. Golden identici al byte, perché i loro incroci con i centri stanno lontani dal piano. Il caso è un test fisso (`the_back_of_a_hollow_back_is_the_back`), con il suo seme nel file delle regressioni; proptest ripassato con 3000 casi.

## Da M6-T04 (2026-12-09)

`Engine::plan_sketch(&Sketch) -> Result<SketchPlan, SketchProblem>` in `crates/mou-core/src/engine/sketch.rs`; generatore `crates/mou-core/examples/make_sketches.rs` → `tests/sketches/*.json`; test `crates/mou-core/tests/sketch_plan.rs`; bench `scene/sketch_plan` (budget 20 ms).

- **Il piano.** Solo edit esistenti, con gli id di un documento nuovo (nodi, linee, pezzi da 0), nell'ordine: `SetSymmetry`, `AddNode` dei punti usati da linee o pince, ogni linea con i suoi nodi e `AddCurve`, ogni pince (nodo della punta, linea tesa), `AddPiece` (+ `SetPieceCopies` se `mirrored`), `SetCurveDrop`, `SetHemFan`, `SetEdgeCentre`, `SetEase`. `SketchPlan` porta anche il nodo di ogni punto, la linea di ogni linea e pince, il pezzo di ogni pezzo: servono a T05 per riportare i problemi del taglio ai posti dello schizzo. Il documento non si tocca; nomi dei pezzi vuoti ("Pezzo N"). Il corpo è quello del motore com'è (taglia, forma, agio attuali); l'agio dello schizzo è l'ultimo edit.
- **Punti.** Due punti entro 1 mm sono un nodo solo (M6-D3). Con `symmetric` un punto entro 5 mm dalla linea di mezzo va su di essa al bit, uno a destra è `rightSide`. `onLine`: i due landmark entro 5 mm dalla linea, se no `offBody`; `cross`: il punto di `a` entro 10 mm da `b`, se no `offBody`.
- **Fianchi, scelta:** un `cross` con SideL/SideR usa `Half::Any` e ignora `side` (non lo rifiuto: è una parola senza senso su quella linea, rifiutarla farebbe fallire il modello per niente). Test: `back` dà lo stesso piano di `front`.
- **`trace`.** Nodi ogni 30 mm su punti del riferimento (come le ricette, metà di "Ricalca"); passa per **ogni punto usato da una linea o da una pince che sta entro 5 mm dal riferimento tra i due estremi**, di qualunque tipo (landmark compresi: senza WaistSideL sulla vita il fianco non si chiude). Su un anello da `from` a `to` va nel verso dell'anello; con `symmetric` prende l'arco sulla metà sinistra (gli anelli vanno davanti → sinistra → dietro). Tutto il riferimento con `symmetric`: il tratto di sinistra come "Ricalca"; CenterFront/Back con lo specchio → `overlaps` con la linea di mezzo; riferimenti di destra → `rightSide`.
- **Problemi aggiunti a `SketchProblem`** (TS rigenerato, `LineFault` nuovo): `offBody`, `rightSide`, `unreachable`, `lineInvalid {what: endOffLine|noPath|crossing|shape|dartFree}`, `overlaps {with}` (stessa regola di "Ricalca", e due linee con un segmento tra gli stessi due nodi), `pieceOpen` (`inside` su una linea, su una pince o sulla linea di mezzo), `twin` (stesso punto), `edgeOff` (centro senza `symmetric`), `hemRefused` (livello sopra la linea o oltre 1500 mm). Le classi 5–6 vere (zona chiusa, disco, vestibile, cuciture) restano a T05.
- **Orli a livello:** ginocchio 0,285, polpaccio 0,162, caviglia 0,039 della statura sopra Sole (Drillis–Contini), pavimento 10 mm; la caduta è dall'altezza media dei nodi della linea. Stime da confermare in tela.
- **Ruota → `SetHemFan`:** il ventaglio di ogni pezzo è la ruota divisa per i pezzi di stoffa lungo l'orlo, contati dalle linee che finiscono sull'orlo (aperto: tagli + 1; anello: tagli, almeno 1), ×2 con lo specchio o con tutti i pezzi `mirrored`. È una stima strutturale: T05 deve confrontare `wheelDeg` con quanto chiesto. Sui tre capi a ruota esce giusta (±0,02°).
- **Gli schizzi.** Sette: gonna, corpetto, gonna-piega, corpetto-piega, gonna-ruota, abito, abito-monospalla (fuori corpetto-manica e gonna-guidata). Dove la ricetta usa cose che lo schizzo non ha (raggio a un'altezza, punto "sotto", vita sotto il seno) lo schizzo usa il piazzamento più vicino; la pince di spalla è "verso un punto a 80 mm, stop 0". Alle taglie 38, 44, 54: stessi pezzi e stesse cuciture dei golden, stato `ok`, cucitura peggiore 0,008 mm, solo note `snug`.
- **40 punti stretti:** l'abito monospalla con l'elenco di T01 ne vuole 41. La spallina è ora `onLine` ShoulderLineL da NeckSideL a ShoulderL a 0,3 invece di `toward` dal landmark NeckSideL: un punto in meno. Per T09: il limite di 40 è al bordo per un abito con sei pince.
- **Tempi:** 0,7–1,5 ms per piano alla 44 (release), bench 2,5 ms con la macchina carica.
- Visibilità: `edit_ops::{grown_box, boxes_meet, end_point, overlaps}` e `sketch::place` ora `pub(crate)`; in `make_golden.rs` sono `pub` le costanti dell'abito monospalla che il generatore usa (golden invariati).
- **Seconda revisione: `toward` sui corpi casuali.** Nessun errore di piazzamento, due difetti del test. (1) Il test misurava "quanto avanti" con una nuova linea tesa dall'inizio al punto: su un corpo con sottoseno più grande del seno (pince fianco → punto seno, 15 mm prima) il punto è a 171,00 mm lungo la linea, come chiesto, ma il risolutore trova verso di lui un'altra geodetica locale lunga 171,15 mm. Ora si misura la lunghezza d'arco della linea fino al punto (tolleranza 0,01 mm), che è ciò che `point_along` promette. (2) Un punto dentro una faccia, letto nella forma canonica, scatta sullo spigolo (`BARY_SNAP` = 1e-4 del lato, fino a 5 µm): "sulla linea" ora ha tolleranza 5 µm (`ON_LINE_MM`), anche nel test di mou-mesh. I due corpi sono test fissi, i semi stanno nei file delle regressioni. `with_cases(n)` ignorava `PROPTEST_CASES`: ora i due file lo leggono (`cases(n)`); passati con `PROPTEST_CASES=3000` (mou-mesh 65 s, mou-geodesic 172 s). La geodetica non più corta verso un punto della linea tesa è una cosa da sapere per il risolutore, non un difetto di T03.

## Da M6-T05 (2026-12-09)

`Command::DrawSketch { json, gesture }` → `SketchScene` (`crates/mou-core/src/scene/sketch.rs`) su un motore di servizio suo, sezione `sketch` = `SketchView { state, attempt, problems, feedback, reason }` (`state`: `idle|checking|accepted|refused|declined`; `reason` è il motivo del no del modello: la UI non legge la risposta). Test `crates/mou-core/tests/{sketch_check.rs,sketch_no_alloc.rs}`, schizzi rotti generati da `make_sketches.rs` in `tests/sketches/broken/<chiave>.json`, bench `scene/sketch_check` (1,5 s) e `scene/sketch_check_slice` (6 ms).

- **Fette.** Lettura; albero, corpo e motore (solo la prima volta, come le taglie con D122); documento nuovo con il corpo dell'utente (`avatar`, tessuto) e l'agio dello schizzo già messo, così il corpo si fa una volta; corpo senza agio; agio; piano (T04) applicato; curve e taglio col motore di servizio **in modalità pezzi** (il taglio ha fette sue, non insieme all'inizio dell'appiattimento) e classe 5 subito dopo il taglio, prima di appiattire; poi appiattimento a fette di 3,5 ms. Se le misure dell'utente cambiano durante la verifica, riparte dal documento. Una fetta di schizzo per frame ha la precedenza sulla verifica delle taglie (un motore di servizio per frame). Due motori di servizio (taglie e schizzo): memoria doppia, da rivedere se il WASM stringe.
- **Classi 5–6 → `SketchProblem`.** Stato del pezzo: `notDisk` → `pieceOpen`, `notWearable` → `pieceNotWearable` (nuovo), `twin` → `twin {first}`. Tavolo: `flipped`/`overlap`/`failed`/taglio/piega/apertura → `blocked {why}` (nuovo `BlockedWhy`: `noPieces|flipped|overlap|notFlattened|cutLine|notOnFold|opening|other`); orlo o ruota che non entrano → `hemRefused` sull'orlo dello schizzo; `tight {pct}` (oltre il 12 %, `TIGHT_LIMIT`), `edgeOff` su un pezzo (oltre al centro senza specchio di T04); `seamOff {diffMm}` per ogni cucitura con `diffMm` stampato o differenza cucita ≥ 1 mm, sulla linea (o pince, o centro) dello schizzo; `wheelOff {askedDeg, gotDeg}` (nuovo) se `wheelDeg` dell'orlo si scosta più di 1° dalla ruota chiesta; `closedAround` (nuovo; D116 è una nota del tavolo, qui rifiuta). Si accetta solo con tutti i pezzi `ok`, `SizeState::Ok` e cucitura peggiore < 1 mm (D138).
- **Testo per il modello** (`feedback`): inglese, una riga per problema con chiave, posto (`lines[4] "side"`, `hems[0] (line "hem")`), numeri (mm e % al decimo, gradi all'unità) e una frase fissa per chiave. Gli id escono solo se passano `valid_id`; anche con un problema delle classi 1–2 il core rilegge lo schizzo per nominare i posti. Test: una frase al posto di un id non arriva nel testo.
- **Stima della ruota (T04) verificata:** sui sette schizzi buoni la ruota esce giusta; la stima sbaglia quando i pezzi lungo l'orlo non hanno tutti lo stesso `mirrored` (schizzo rotto `wheelOff`: quarto di ruota, davanti tagliato due volte e dietro una → 135°).
- **Schizzi rotti** (dalla gonna salvo dove detto): `seamOff` = linea dei fianchi in due, orlo +400 solo sul davanti (400,0 mm); `tight` = corpetto senza pince (18,2 %); `hemRefused` = corpetto con orlo +1500 sulla vita; `pieceOpen` = vita e fianchi interi senza linee verticali (un tubo); `pieceNotWearable` = senza la linea dell'orlo; `closedAround` = gonna-piega con tutti i centri in piega; `blocked` = nessun pezzo. `edgeOff` resta quello di T04 (un `edgeOff` del tavolo è una rete di sicurezza che uno schizzo non sa provocare).
- **Tempi** (macchina con carico 55–65, minimo su 54 prove): abito monospalla intero, prima verifica della sessione, 62 ms (budget 1,5 s). Fette: tutte sotto 4,1 ms tranne **il primo campo dell'agio del corpo di servizio, 7,1 ms** (mediana 12,5 col carico). Succede solo alla prima verifica con agio quando il corpo della UI non ha un campo da condividere (agio 0, il caso di un progetto nuovo): `EaseField::rebuild` costruisce l'albero del suo spazio di lavoro. **Aperto, serve mou-mesh:** un modo per dare a `EaseWorkspace` un albero già costruito (o costruirlo a parte), così l'albero si fa in una fetta sua come quello del corpo (≈ 3,4 ms) e il campo scende a ≈ 3 ms. Non l'ho toccato (algoritmi di mou-mesh). Stesso buco per la verifica delle taglie di un capo con agio su un corpo della UI senza agio.
- Per T06: `Engine::sketch_accepted()` dà schizzo, piano (con gli id di un documento nuovo, calcolato sul corpo dell'utente) e gesto del `drawSketch` accettato.
- **Ruota mista (dopo T05).** `fabric_along` conta ogni pezzo lungo l'orlo una volta, per le volte che è tagliato (2 se specchiato, in piega o con `symmetric`, 1 altrimenti), come `wheelDeg`: ogni tratto dell'orlo va al pezzo il cui punto `inside` raggiunge il suo mezzo con una linea tesa che non incrocia linee dello schizzo (altrimenti il più vicino). Davanti doppio e dietro singolo: 90°/360° esatti entro 0,05° (`sketch_plan.rs`), piano ≤ 2,3 ms.
- `wheelOff` rigenerato come caso davvero irraggiungibile: ruota di un quarto chiesta alla vita (orlo 0 mm, nessun pezzo ha lì un orlo) → 0°. Il testo fisso di `wheelOff` in `scene/sketch.rs` ora dice di mettere la ruota sul bordo libero in basso dei pezzi, non su vita o cuciture.

## Da M6-T06 (2026-12-09)

`crates/mou-core/src/engine/garment.rs`; `EditLabel::DrawGarment` (TS rigenerato, testo "Capo dalla frase" in `strings.ts`); test `crates/mou-core/tests/sketch_apply.rs` e `a_garment_is_one_step_kept_or_discarded` in `tests/history_model.rs`; bench `scene/sketch_apply` (budget 16 ms).

- **Il capo.** `Engine::sketch_document(doc, plan)`: documento nuovo con corpo e **tessuto** dell'utente (quelli con cui il motore di servizio l'ha verificato) e gli edit del piano. Entra con `Edit::ReplaceDocument` nel blocco aperto del gesto del `drawSketch`, etichetta `drawGarment`, alla fine dell'aggiornamento in cui la verifica accetta. `EndGesture` lo tiene (un Annulla toglie tutto e ridà il documento di prima al bit), `CancelGesture` lo scarta senza Ripeti. Il gesto aperto di un'altra cosa (un cursore) viene chiuso prima, come fa `openExample`. Selezione, hover e trascinamenti del documento di prima si azzerano (`forget_interaction`, ora condiviso con `load_document`).
- **`loaded`.** `drawGarment` conta come un caricamento (`HistoryView.loaded` = il suo step): un capo dalla frase è un capo nuovo, "Salva" non riscrive il file aperto prima. Annullarlo ridà il `loaded` di prima.
- **Un secondo schizzo** accettato mentre il capo del primo è ancora nel suo blocco aperto: il blocco del primo si annulla e il secondo entra al suo posto (un passo solo, anche con lo stesso gesto). Finché il secondo è in verifica resta il primo; se il secondo è rifiutato resta il primo (lo scarta la UI con `cancelGesture`, T13). Un capo già tenuto non si tocca: il secondo è un passo sopra.
- **Una volta per tentativo** (`attempt` della vista), e mai mentre la penna disegna o il tavolo trascina (`tool_gesture_open`): allora aspetta la fine del gesto. `Engine::sketch_preview()` dà il gesto del capo mostrato finché il suo blocco è aperto.
- **Arrivo a fette.** Tutto in un aggiornamento sarebbe corpo (primo campo dell'agio, ~7–9 ms) + curve + taglio + prima fetta di appiattimento, ~25 ms. Finché la scena non lo raggiunge (`Engine::garment_arriving()`, stato in `GarmentState`), il motore della UI lavora in fette di 8 ms (`GARMENT_SLICE_MS`, lo stesso `slice` dei motori di servizio): curve e appiattimento prendono il resto; se il corpo ha preso metà fetta o più, il resto del grafo passa all'aggiornamento dopo (i dirty restano). `settle()` aspetta anche `garment_arriving`. Test: con l'orologio il capo arriva allo stesso documento, alle stesse viste e alla stessa geometria del tavolo che senza.
- **Tempi** (`scene/sketch_apply`, abito monospalla alla 44 nel tavolo, aggiornamento più lungo dall'accettazione all'arrivo): sulla sonda ~8–10 ms per aggiornamento (primo: il corpo da solo, 8,6 ms); il bench (massimo per iterazione) con carico 100–160 su 12 core 12,6–20 ms, con carico 50 43–57 ms: le fette sono 8–10 ms e i picchi (20–50 ms) cadono in posti a caso, cioè preemption. **Da rimisurare a macchina scarica**; il budget non è verificato qui. Il D148 (`prepare_ease_workspace`) potrebbe dividere anche il primo campo della UI in due fette: non usato qui.
- `sketch_check.rs`: `the_live_scene_does_not_change_during_the_check` ora si ferma al fotogramma che accetta (da lì il capo si vede); la modifica è finita nel commit eedbdec di un altro autore.

## Correzioni M6-a-1 (M2, M4, m5)

`crates/mou-core/src/engine/garment.rs`, `History::discard_step`, `SketchScene::{withdraw, recheck, set_garment}`, `SketchView.{shown, discardable}` (TS rigenerato); test in `crates/mou-core/tests/sketch_apply.rs` (`cancel_withdraws_a_sketch_not_yet_shown`, `discard_after_edits_on_the_garment`, `a_garment_waiting_is_checked_again_on_new_measures`), `history_model.rs` e `history.rs`.

- **M2, ritiro.** `cancelGesture(g)` con il gesto di uno schizzo in verifica, o accettato e non ancora mostrato (aspetta la penna), lo ritira: la verifica si ferma, nessun capo arriva dopo, la vista torna `idle`. Così la scadenza dei 30 s di `drawSketchExample` ferma davvero la richiesta.
- **m5, misure cambiate nell'attesa.** Se il capo accettato aspetta la fine di un gesto e intanto il corpo cambia, prima di mostrarlo lo schizzo si verifica di nuovo sul corpo nuovo (la vista torna `checking`).
- **M4, testo della decisione (da copiare in `DECISIONS.md`):**

  **D149 — "Scarta" toglie il capo dalla frase anche dopo i ritocchi (revisione M6-a-1, M4).** Finché il capo dalla frase non è tenuto, "Scarta" riporta il documento a com'era prima del capo, ritocchi fatti nel frattempo compresi, e non lascia nulla da ripetere. I ritocchi in anteprima restano passi propri: un Annulla toglie l'ultimo ritocco, non il capo intero. Scartato vuol dire scartato: chi non sa di modellistica si aspetta che il pulsante accanto all'anteprima tolga quello che vede, qualunque cosa abbia toccato. L'alternativa (i ritocchi entrano nel blocco del capo) è stata scartata perché un Annulla dopo aver spostato una linea toglierebbe tutto il capo, e un gesto della penna annullato a metà non potrebbe più tornare indietro da solo. "Scarta" non è un comando nuovo: è `cancelGesture` con il gesto del `drawSketch`; "Tieni" resta `endGesture`. Lo scarto si può fare finché il documento mostrato viene dal capo (`HistoryView.loaded` è il suo `drawGarment`): annullato il capo, o aperto un altro documento, non c'è niente da scartare; un Ripeti lo riporta scartabile. Mentre la penna disegna lo scarto aspetta (il gesto della penna resta intero). La vista dice tutto: `SketchView.shown` (il capo di questo tentativo è sulla scena) e `SketchView.discardable` ("Scarta" lo toglie ancora); la UI mostra "Tieni" e "Scarta" solo con `discardable`.

## Correzioni M6-a-1 (M6, m4, m8)

`crates/mou-core/examples/make_golden.rs` (`ONE_SHOULDER_HEM_DROP_MM`), `tests/golden/abito-monospalla/{project,expected}.json`, `tests/sketches/abito-monospalla.json`, `crates/mou-core/tests/one_shoulder.rs`, `crates/mou-mesh/src/body/place.rs`, `crates/mou-mesh/tests/body_place.rs`, PDF in `out/prove/M6-a/`.

- **M6, orlo dell'abito monospalla a +380** (era +420). Misurato alla 54 su A0 (gonna davanti): agio 5 bloccato a 430; agio 10 bloccato a 420; agio 20 bloccato già a 400 (alla 52 a 420). 400 come `gonna` non basta per l'agio 20 alla 54, quindi 380: con agio 5, 10 e 20 alle taglie 52 e 54 A0 regge. L'orlo è a 420 mm sotto la vita. Test nuovo `the_skirt_fits_a0_at_size_54_with_a_margin`: alla 54 regge l'orlo +30 mm (`A0_HEM_MARGIN_MM`; misurati 50), e regge agio 10 e 20 alle 52 e 54. Golden e schizzo rigenerati (`make_golden`, `make_sketches`: gli altri otto golden e gli altri schizzi uguali al byte). PDF alla 44: 33 A4 oppure 3 A0, 2 m di tela alta 140 cm (prima 36 A4, 2,1 m).
- **m4, `onLine` su un anello prende il verso più corto** tra `from` e `to` (a pari lunghezza quello dell'anello): `waistFront → waistSideR` a `t = 0,5` cade sul davanti a metà, non più dietro a sinistra. Test `a_ring_is_taken_the_shorter_way` (taglie 38, 44, 54) e il caso in `ON_LINE`; `run_from` segue lo stesso verso. Gli schizzi esistenti non cambiano (i loro quarti di vita sono già nel verso corto).
- **m8, `arc_param` con un segmento di lunghezza zero**: la stessa guardia di `segment_distance` (`max(f32::MIN_POSITIVE)`), il punto è l'inizio del segmento. Test `arc_param_with_coincident_points`.

## Correzioni M6-a-1 (M1, M3, M5, m3, m6)

`crates/mou-core/src/{sketch.rs, engine/sketch.rs, scene/sketch.rs}`, `examples/make_sketches.rs`, schizzi e rotti rigenerati, `SketchProblem.ts` e `sketch.schema.json` rigenerati; test in `sketch_json.rs`, `sketch_plan.rs`, `sketch_check.rs`; bench `scene/sketch_plan_worst`.

- **M1, `copiesMismatch` (nuovo, schizzo rotto `broken/copiesMismatch.json`: la gonna col mezzo davanti tagliato una volta).** Con `symmetric` spento, una cucitura tra un pezzo `mirrored` e uno tagliato una volta è un problema, salvo che il pezzo singolo stia a cavallo della mezzeria: almeno il 10 % dei triangoli della sua regione su ciascuna metà del corpo (`straddles`, dal taglio e dalla mappa dello specchio; senza taglio o specchio non si rifiuta). Test `a_whole_piece_cut_once_sews_to_a_mirrored_pair`: davanti intero tagliato una volta e mezzo dietro tagliato due volte, accettato. `a_wheel_on_pieces_cut_a_different_number_of_times` resta verde (è un test del piano, non passa dalla verifica; il suo dietro singolo è un quarto, la verifica lo rifiuterebbe).
- **M3, `cross` senza lato.** `Half::Any` sempre; `side` tolto dal vocabolario e dallo schema (una risposta che lo scrive è `malformed/unknownField`). Misurato alle nove taglie: le 25 coppie di linee di riferimento che si incontrano lo fanno una volta, entro 1,15 mm, i due ordini entro 2 mm; le altre sono a più di 20 mm. `CROSS_MM` da 10 a 3. Test `every_crossing_in_both_orders_at_the_nine_sizes` (13 × 12 coppie ordinate, nove taglie: piano ok e stesso punto nei due ordini, oppure `offBody`). `abito-monospalla.json` senza `side` (commit a8adf91: il commit 7818463 l'aveva rimesso). Il mutatore `cross[i].side` di `sketch_mutations.rs` ora produce un `malformed`. `docs/plans/M6.md` §3 parla ancora di `side` nel `cross`: va tolto lì quando si tocca il piano.
- **M5, piano a fette.** `Engine::plan_sketch_start` (punti, linee, pince, controlli prima del taglio) e `Engine::plan_sketch_step` (i pezzi di stoffa lungo un orlo con ruota per fetta, poi gli edit); `plan_sketch` li fa tutti insieme. La verifica ha la fase `Wheels`, una fetta per aggiornamento. `crosses_none` guarda solo le linee il cui box incontra quello della linea tesa. Bench `scene/sketch_plan_worst` (budget 6 ms, `make_sketches::flounced_skirt`: 40 punti, 11 linee, 8 pezzi, ruota piena su ogni linea): fetta più lunga 4,2 ms a macchina carica (prima un solo aggiornamento di 33 ms). `scene/sketch_plan` (abito monospalla, tutto insieme) 1,9 ms. Non rimisurati qui: `sketch_check_slice` a macchina scarica e in WASM.
- **m3.** Un orlo senza ruota su una linea dove nessun pezzo ha un orlo è `hemRefused` (con la ruota resta `wheelOff`); un centro su un pezzo che non tocca quel centro del corpo è `edgeOff` sul centro, con un testo suo per il modello. Test `hems_and_centres_the_garment_does_not_have`.
- **m6.** `cites` di `unknownRef` e `id` di `duplicate` restano nel core (`#[serde(skip)]`, `#[ts(skip)]`): servono solo al testo per il modello. Test `the_ids_of_the_model_do_not_reach_the_ui`.


**Correzione (review M6-a-2 m16).** La riga sopra sul `side` ancora in `docs/plans/M6.md` è superata: `side` è stato tolto in 34bf1e0.

## Correzioni M6-a-2 (M1)

`crates/mou-core/src/scene/sketch.rs` (`copies_problems`, `CopyCheck`; tolti `straddles` e `STRADDLE_SHARE`), `src/sketch.rs` (`SketchProblem::HalfGarment`, nuovo), `SketchProblem.ts` rigenerato, `examples/make_sketches.rs` (`BROKEN_MORE`, `copies_skirt`), schizzi rotti nuovi in `tests/sketches/broken/`; test in `sketch_check.rs`.

- **Niente quota, si guarda la cucitura.** Senza `symmetric`, per ogni cucitura tra un pezzo `mirrored` (A) e uno tagliato una volta (B): l'immagine speculare del tratto cucito (mappa dello specchio del corpo, vertice per vertice del taglio) deve stare entro `COPY_ON_LINE_MM` (5 mm, come `ON_LINE_MM` del piano) su un **bordo libero di un pezzo tagliato una volta** (un tratto del suo contorno con dall'altra parte nessun pezzo). Lì si cuce la seconda copia di A. Altrimenti `copiesMismatch`. Il pezzo intero simmetrico ha l'immagine sull'altro fianco; il mezzo pezzo, la scheggia oltre la mezzeria e il tre quarti (l'immagine cade dentro il pezzo) no; due mezzi davanti diversi, ognuno una volta, passano (l'immagine cade sul bordo libero dell'altro mezzo davanti).
- **`halfGarment` (nuovo).** Senza `symmetric`, un pezzo tagliato una volta con un bordo libero lungo un centro del corpo (punti la cui immagine speculare dista ≤ `CENTRE_MM` 0,5 mm) lungo almeno `HALF_CENTRE_MM` (30 mm), senza pezzi dall'altra parte: mezzo capo. Testo: "Make every piece mirrored, or set symmetric." Non si ripete su un pezzo già in un `copiesMismatch`. Chiave nuova invece di riusare `copiesMismatch`: non c'è un pezzo `with` e il rimedio è diverso.
- **Testo di `copiesMismatch`**: tre vie, mirrored anche lui, intero a cavallo della mezzeria, oppure disegnare anche l'altra metà tagliata una volta.
- **Misure (38, 44, 54).** Accettati: distanza peggiore dell'immagine 0,00 mm, bordo libero sul centro ≤ 0,2 mm. Rifiutati: immagine a 107–266 mm dal bordo libero più vicino, bordo sul centro 215–358 mm. Margini larghi da tutte e due le parti.
- **Schizzi rotti**: `halfGarment.json` (gonna, tutti `mirrored: false`, in `BROKEN`), e in `BROKEN_MORE` (con la chiave attesa, non per forza la prima) `halfGarment-corpetto`, `copiesMismatch-sliver05` e `-sliver10` (davanti a `t = 0,05` e `0,1` del quarto destro di vita, linea tesa fino al centro davanti dei fianchi), `copiesMismatch-threeQuarter`. Test `the_copies_that_miss_half_a_garment_are_refused` (alle tre taglie, e i testi dicono le vie d'uscita), `a_whole_piece_cut_once_sews_to_a_mirrored_pair` (davanti intero, due mezzi davanti diversi con una pince solo a sinistra: accettati alle tre taglie; davanti intero con mezzo dietro tagliato una volta: ora `halfGarment`, prima era accettato a torto), `the_good_sketches_are_accepted_at_38_and_54`.
- `docs/plans/M6.md` §5 (riga di `copiesMismatch`) va allineato: due regole sulla cucitura e `halfGarment`. Lasciato a chi tiene il file (m16).

## Correzioni M6-a-2 (M7, m10–m13)

- **M7.** `put_garment` registra l'anteprima solo se il passo `drawGarment` c'è stato davvero (`History::step` cambiato attorno ad `apply_labeled`). Un documento già uguale al capo non fa passi: `shown` vero, `discardable` falso, niente `arriving`; "Scarta" e un terzo schizzo non toccano il capo tenuto né i ritocchi. Test in `sketch_apply.rs`: `the_same_sketch_after_keep_is_not_discarded`, `a_third_sketch_keeps_the_garment_of_the_same_twice`, `the_same_sketch_on_its_file_is_not_discarded`.
- **m10.** "Scarta" con la penna giù non tocca la storia: `cancel_sketch` dice che è rimandato e lo scarto si fa nel primo aggiornamento dopo la fine del gesto della penna (con la linea della penna, che sta sopra il capo). "Tieni" nel frattempo lo annulla. Test `discard_waits_for_the_pen` (prima e dopo il primo edit della penna).
- **m11.** `SketchView.discardable` viene solo da `Engine::sketch_preview()`, qualunque sia lo stato dell'ultimo schizzo; campo nuovo `SketchView.previewGesture` (il gesto da mandare con `endGesture` / `cancelGesture`, `null` senza anteprima). `shown` vale finché `HistoryView.loaded` è quello di subito dopo il capo (Annulla lo spegne, Ripeti lo riaccende). Test `a_refused_sketch_keeps_the_preview_in_the_view`, `shown_follows_undo_of_the_garment`.
- **m12.** `trace` tra due punti di un anello prende il verso più corto; a pari lunghezza (scarto entro `RING_TIE_SHARE`, 1% dell'anello) il verso dell'anello. Il margine serve: da centro davanti a centro dietro le due metà della vita sono uguali a meno di 1e-5 dell'anello, e senza margine la gonna alla 54 passava a destra. Test `a_trace_on_a_ring_takes_the_shorter_way` (22 edit prima, ora quanto il quarto sinistro). Da segnalare a `geometra`: `Placer::on_ref_line` (`onLine`) confronta i due versi senza margine, quindi `onLine` da `waistFront` a `waistBack` può cambiare lato per un arrotondamento; non toccato (è in `mou-mesh`).
- **m13.** Il piano è a fette di lavoro limitato: la prima solo i punti; poi le linee (`LINE_SLICE_SEGMENTS` = 80 segmenti), le pince, le sovrapposizioni (`OVERLAP_SLICE_TESTS` = 400 000 prove punto-segmento), i controlli dei pezzi, i tratti degli orli (`HEM_SLICE_TAUT` = 48 linee tese), gli edit. `scene/sketch_plan_worst` misura la fascia a 16 colonne (`make_sketches::banded_skirt(false)`: 40 punti, 18 linee, 7 pezzi, ruota su vita e anello) e la stessa con 24 linee `soft` a serpentina su 38 punti (`banded_skirt(true)`, rifiutata per `overlaps` dopo aver disegnato tutte le linee): fetta più lunga 2,3 ms (prima 4,9 ms la fetta d'orlo al minimo, 9,5 ms la prima fetta). La gonna a balze passa da 13 a 14 fette. Misura in WASM non rifatta.

Testo di D149 da sostituire (dalla frase "Lo scarto si può fare…" alla fine):

> Lo scarto si può fare finché il documento mostrato viene dal capo (`HistoryView.loaded` è il suo `drawGarment`): annullato il capo, o aperto un altro documento, non c'è niente da scartare; un Ripeti lo riporta scartabile. Uno schizzo il cui capo è già il documento (lo stesso schizzo dopo "Tieni", un file uguale) non fa passi e non lascia niente da scartare. Mentre la penna disegna lo scarto aspetta: la storia non si tocca e lo scarto si fa alla fine del gesto della penna, linea della penna compresa; un "Tieni" nel frattempo lo annulla. La vista dice tutto: `SketchView.shown` (il capo di questo tentativo è sulla scena e il documento viene ancora da lui), `SketchView.discardable` ("Scarta" toglie ancora un capo, di questo tentativo o di uno prima, anche se l'ultimo schizzo è rifiutato o in verifica) e `SketchView.previewGesture` (il gesto da mandare con `endGesture` e `cancelGesture`); la UI mostra "Tieni" e "Scarta" solo con `discardable`, e usa `previewGesture`.

## Tempi dello schizzo in WASM (2026-12-16)

Finora `scene/sketch_check_slice` (4,66 ms) e `scene/sketch_plan_worst` (2,07 ms) esistevano
solo in nativo. Misurati in WASM (Node 24.14, V8) con 40 ripetizioni dopo 5 di riscaldamento;
per ripetizione si prende il massimo per fetta, come nei bench nativi (stessa logica di
`sketch_slices` e `sketch_plan_worst`, orologio `performance.now()`):

| bench | mediana | peggiore | budget |
|---|---|---|---|
| `sketch_check_slice` (abito monospalla) | 4,38 ms | 5,31 ms (seconda prova 5,65) | 6 ms |
| `sketch_plan_worst` (due fasce) | 2,94 ms | 3,15 ms | 6 ms |

Entro il budget, ma il margine sul controllo e' stretto (peggiore 5,3-5,7 ms). Carico a 1
minuto durante le prove valide: 3,2-3,5 (altri autori attivi). Una prova a carico 4,1-4,5 ha
dato picchi di 8,9 ms e 6,7 ms: sotto carico il budget si supera, quindi la misura va ripetuta
a macchina libera.

Come rifarla: crate usa-e-getta fuori dal repo con dipendenza per percorso su `mou-core`
(senza `gpu`), che include `crates/mou-core/examples/make_sketches.rs` come modulo (`#[path]`),
profilo come `wasm-release` (opt 3, lto fat, codegen-units 1), `+simd128` da
`.cargo/config.toml`, `cargo build --release --target wasm32-unknown-unknown`,
`wasm-bindgen --target nodejs`, `wasm-opt -O3` con le stesse feature di
`scripts/build-wasm.mjs`; poi un ciclo in Node che chiama le due funzioni.

Non verificato: Chrome/Firefox (V8 di Node e' vicino a Chrome ma non uguale; nel browser le
fette girano nel thread con il resto della pagina); dispositivi piu' lenti di questo portatile;
il bridge `mou-wasm` reale (qui l'engine e' chiamato direttamente, senza serializzazione
dell'update verso JS oltre `write_update_json`). Lo harness non e' nel repo.

## Fette del controllo dello schizzo e delle taglie (2026-12-16)

`engine/service.rs`, `scene/{sizes,sketch,pattern,body}.rs` in `mou-core`; `EaseWorkspace::prepare` in `mou-mesh` (prende un albero già fatto, l'algoritmo è lo stesso). Commit fd225c8.

- **Appiattimento a unità.** Sui motori di servizio (`PatternInput::paced`) un'unità (partenza, passi rigidi, prima unità dell'assestamento, le altre) comincia solo se ci sta in quel che resta di 2,5 ms (`SIZES_SLICE_MS`, era 3,5), stimata dal tempo per triangolo delle precedenti, come già fa `drape.rs`. L'orologio decide in quale fetta va un'unità, mai il risultato. Il motore della UI lavora come prima.
- **Corpo e taglio.** Forma, campo dell'agio, agio con le curve, taglio: una fetta ciascuno.
- **Alberi.** L'albero neutro e quello del primo campo dell'agio (D148) non si costruiscono più: copia di quello del corpo, riadattata. Uguale al bit (test `a_body_in_steps_is_the_body_of_one_update`).

Fetta più lunga per fase, mediana di 20 ripetizioni (10 per le taglie), ms. Nativo: prove a carico basso (circa 3-5). WASM (Node): prima e dopo una di seguito all'altra, carico circa 6.

| fase | nativo prima | dopo | WASM prima | dopo |
|---|---|---|---|---|
| schizzo: appiattimento | 4,62 | 2,69 | 5,14 | 3,34 |
| schizzo: curve e taglio | 3,40 | 2,62 | 5,40 | 3,69 |
| schizzo: albero dell'agio | 3,63 | 0,36 | 5,10 | 0,48 |
| schizzo: albero neutro | 3,25 | 0,09 | 4,58 | 0,12 |
| schizzo: campo dell'agio | 2,86 | 2,71 | 4,34 | 4,04 |
| taglie: corpo (ora il solo campo) | 4,20 | 3,28 | 6,62 | 4,44 |
| taglie: appiattimento | 4,57 | 2,75 | 6,52 | 2,97 |
| **schizzo, fetta più lunga** | **4,62** | **2,80** | **5,51** | **4,06** |
| **taglie, fetta più lunga** | **4,75** | **3,28** | **6,62** | **4,44** |
| **prima volta taglie, fetta più lunga** | **4,84** | **3,28** | **6,34** | **4,47** |
| schizzo, lavoro totale | 46,4 | 41,4 | 70,2 | 57,5 |
| taglie, lavoro totale | 168,2 | 166,4 | 241,6 | 227,2 |

- **Più fotogrammi.** Una fetta per fotogramma: lo schizzo passa da 22 a 29 fette (WASM 25 → 34), le taglie da 48 a 85 (WASM 59 → 101, o 53 a carico minore). A 60 Hz il controllo delle taglie dura circa 1,4-1,7 s invece di 0,8-1,0.
- **Resta sopra 3 ms il campo dell'agio** (`EaseField::rebuild`, 2,7-3,3 nativo, 4,0-4,5 WASM): una sola chiamata di `mou-mesh`. Per dividerlo servirebbe un rifacimento a riprese (`rooms` per blocchi di vertici, poi pendenze e pieghe), con lo stato tra una fetta e l'altra nel workspace. Non toccato.
- **Stesso risultato.** Test `the_check_in_slices_is_the_check_in_one_update` (schizzo e taglie, con il PDF annidato). Confronto una tantum con il codice di prima: 32 schizzi a 38, 44 e 54 e i nove golden (controllo delle taglie e PDF a tre taglie), con e senza orologio, uguali al bit.
- **Da rifare a macchina scarica**: il WASM balla con il carico (totale delle taglie nella prova migliore di prima 203 ms, in quella migliore di dopo 219). I bench criterion non sono stati rifatti; `benches/budgets.json` e le baseline non cambiano.
