# Note di lavoro — Autocollisione tela–tela

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Note tra i task di `docs/plans/autocollisione.md` (`AC-Txx`). Le decisioni del piano si citano come AC-D1…AC-D11 finché il coordinamento non le copia in `docs/DECISIONS.md` con i numeri D definitivi.

## Da AC-T01 — contatore esatto degli incroci (2026-12-09)

**API** (`mou-sim/src/cross.rs`): `weld_classes(vertex_count, links, out)` (classe = vertice più basso, link con `rest1 == 0`; i cordoni no); `CrossWork::new()`; `crossings(positions, indices, weld, work) -> Crossings { pairs, first }` (`first` = coppia `[t, u]`, `t < u`, la più bassa); `crossings_each(..., |t, u|)` per chi vuole le coppie; `triangles_cross(t, u)`. `weld` vuoto = ogni vertice classe a sé.

**Che cosa conta.** Una coppia si attraversa se un lato di un triangolo passa per l'interno aperto dell'altro: estremi strettamente ai due lati del piano e i tre volumi di Plücker con lo stesso segno stretto, tutto con `robust::orient3d` sugli `f32` portati in `f64` (AC-D9). Non contano: contatto (vertice, lato o faccia appoggiati), triangoli complanari, un lato che incontra l'altro triangolo esattamente sul bordo. Esclusa ogni coppia con un vertice per parte nella stessa classe saldata (AC-D4; due triangoli con un vertice in comune lo sono già). Un triangolo con un vertice non finito è saltato. **Limite dichiarato:** due teli la cui linea d'incrocio corre tutta lungo lati di entrambi non si contano (coincidenze esatte di `f32`, provato nel test). Fase larga: griglia uniforme ordinata (cella = 2 × lato medio della scatola di un triangolo, almeno 1/128 del capo), coppia contata solo nella cella dell'angolo basso dell'intersezione delle due scatole. Zero allocazioni a regime (`tests/cross_no_alloc.rs`). Nessun benchmark: non è sul percorso del frame (golden e sonde).

**Test** (`mou-sim/tests/cross.rs`): casi a mano (lato per l'interno, di taglio appoggiato / attraverso / lungo il bordo, complanari, degenere, per un vertice: ventaglio inclinato 2 coppie, cono appoggiato 0, linea solo sui lati 0, saldati e cordoni, NaN, triangolo grande tra mille piccoli); proptest: griglia = forza bruta su 142 triangoli (10.011 coppie) su un reticolo di ottavi con saldature a caso, traslazione intera esatta, ordine e verso dei triangoli, simmetria della coppia.

**Abito di oggi** (GPU, forma 1, agio 5, velocità 1; `dress_side.rs`, `exact_crossings`, `--ignored`). Mesh 3 = davanti, 4 e 5 = le due metà del dietro.

| Taglia | Posa | Primo incrocio | A riposo, coppie | Davanti × dietro, per lato: coppie (triangoli) | Dietro × dietro al centro | T20b / T20c (`f32`, a 1 mm dalla cucitura) |
| --- | --- | --- | --- | --- | --- | --- |
| 42 | 0 su 9.618 triangoli | passo 21, 8 coppie (5 + 3) | 338 (passo 328) | 112 (67 + 46), 112 (67 + 46) | 114 (58 + 57) | passo 21; 67 + 46; 49 + 48 |
| 44 | 0 su 9.958 | passo 31, 5 coppie | 342 (passo 384) | 116 (69 + 48), 116 (69 + 48) | 110 (54 + 54) | passo 31; 69 + 48; 47 + 47 |

Ai fianchi i triangoli sono quelli di T20b al triangolo. Al centro dietro il conto esatto ne trova di più (58 + 57 contro 49 + 48): la sonda `f32` saltava le coppie con due vertici a meno di 1 mm, cioè lungo la cucitura, dove qui esclude solo la classe saldata. Nessun telo attraversa se stesso. Criterio 2 del piano (zero a riposo) da raggiungere: oggi 338 / 342.

## Da AC-T02 — oracolo del contatto su CPU (2026-12-09; `bf73be5`, `9f7b722`, `74f4f4a`)

**In breve.** `mou-sim/src/touch.rs` è l'oracolo: lista dei 16 triangoli più vicini per vertice, esclusioni, contatto vertice–triangolo con spessore e attrito, raccolta per vertice in `delta`. Tutti i casi della riga del piano passano (`tests/cpu_touch.rs`, 27 test; `tests/cpu_touch_no_alloc.rs`). `cpu.rs` e `cross.rs` non sono toccati: spento (`refresh` 0) è `cpu::step` al bit. **Due cose da decidere prima della tappa B:** (1) V1 tiene i teli separati ma **due teli liberi a contatto non si fermano più**; V2 (reazione sul triangolo) sì; (2) oltre la velocità che la lista regge, contro la pelle il capo **esplode**, non "resta incrociato". Dettagli sotto.

**API.** `TOUCH_SLOTS` 16, `TOUCH_NONE`, `TOUCH_BACK`, `TouchUniforms` (32 byte, `Pod`; `TouchUniforms::new(fabric, cloth)`), `Near` (`new`, `clear`, `rows`, `row`, `set`), `foot(ab, ac, ap) -> Option<Foot>`, `gap(state, cloth, v, tri)`, `rest_radius_max(cloth)`, `skip_rows(cloth, weld, rings, offsets, entries)`, `refresh(near, state, cloth, skip, u)`, `touch(state, cloth, near, u, t)`, `substep(...)`, `Contact { near, skip, uniforms, refresh, tuning }` e `step(...)`. Per la sonda: `TouchTuning { reaction, thickness_grows }` (`OFF` = come specificato), `touch_tuned`, `substep_tuned`. Scene pronte per T03 e T06 in `tests/touch_common/mod.rs` (`stacked`, `slope`, `u_fold`, `book`, `thrown`, e `Rig` con `crossings`, `layer_gap`, `free_gap`).

**Parametri.** `TOUCH_THICKNESS_MM` 2,0; `TOUCH_REACH_MM` 12; `TOUCH_REFRESH` 30; `SKIP_RINGS` 1; `TOUCH_CELL_SLACK` 1,25 (cella = raggio + 1,25 × la distanza baricentro–vertice più grande sulla carta); `TOUCH_FLAT` 1e-3 (triangolo con altezza sotto un millesimo del lato più lungo: nessun contatto, in nessuna riga); `TOUCH_KEEP` 0,5 (sotto). Nessuno ritarato sui test: sono i valori di partenza del piano più i tre nuovi.

**Scelte dentro il piano.**
- **Distanza** = punto più vicino del triangolo (Ericson §5.1.5, su differenze da `a`), spinta lungo `(p − q)/|p − q|`: il bordo di un triangolo è arrotondato e due triangoli accanto spingono come una superficie.
- **Raccolta = media** dei contatti violati del vertice (un vertice sopra un nodo del reticolo tocca sei triangoli con la stessa risposta: la somma spingerebbe sei volte). Dove due triangoli chiedono spinte diverse la media resta corta della più grande e il resto si chiude nei sotto-passi dopo.
- **Attrito** sullo spostamento relativo `disp_p − Σ β_i·disp_i`, con la stessa quota del punto. Contro un telo fissato è l'attrito della pelle.
- **Esclusioni contate sul capo cucito:** una classe saldata è un punto e gli anelli passano le cuciture. È la sola lettura di AC-D4 che dà una relazione simmetrica (provata nel proptest). T04 può chiamare `skip_rows` o rifarla: il proptest la confronta con la definizione.
- **Fase larga:** tabella hash, e un elemento vale solo se la sua cella è quella cercata. Le righe non dipendono dalla tabella né dall'hash (proptest con 1, 2 e 64 secchi) e nessun triangolo è visto due volte. Sono tutti i triangoli entro il raggio finché nessun triangolo ha la distanza baricentro–vertice oltre `cell − reach`; un triangolo stirato oltre il 25% può mancare. **Per T05:** il filtro sulla cella va fatto anche nello shader.
- Un vertice fissato ha la riga vuota. Ordine per (distanza² in `f32`, indice), confronto esatto. **Per T05:** l'uguaglianza al bit delle righe chiede la stessa aritmetica di `foot`; due distanze a un ulp (contrazioni FMA) possono scambiare due voci. Non misurato.

**Scostamenti dal piano (accettati dal coordinatore; chi segue li rispetta).**
1. **Il bit del lato non si tiene per sempre (AC-D2 / D125).** Perché: il piano di un triangolo non è la superficie. Un vertice appoggiato a 2 mm su un triangolo accanto a una cresta che gira di `φ` è davanti al telo ma dietro il piano del triangolo oltre la cresta, da `2 / tan φ` mm in là (11 mm per 10°, dentro il raggio). Con il bit preso lì e tenuto verrebbe spinto attraverso il telo quando scivola oltre la cresta. Regola scritta: il bit **si tiene** mentre il vertice è **sopra** il triangolo (punto più vicino interno) o a meno di `TOUCH_KEEP` × spessore dal suo bordo; mentre è **di fianco** il bit **segue il vertice**, ripreso a ogni sotto-passo da `touch` e a ogni rinnovo da `refresh`. Test: `a_vertex_slides_over_a_ridge_without_going_through` (cresta a 60°, rinnovo ogni 30: alla partenza il bit del secondo triangolo è "dietro", alla fine "davanti", mai attraverso), `the_side_follows_beside_and_is_kept_over`. Vale finché un vertice fa molto meno di uno spessore a sotto-passo (2 mm in 1/1800 s = 3,6 m/s).
2. **`touch` scrive la lista:** `touch(state, cloth, near: &mut Near, u, t)`, non `near: &Near` come in §4. Perché: è lì che il bit segue il vertice. **Per T06:** `near` è lettura e scrittura in `touch.wgsl`; ogni invocazione scrive solo la sua riga (nessuna corsa), i buffer restano 5. `u: &Uniforms` non è letto dal contatto come specificato.
3. **Un vertice passato attraverso torna indietro per primo.** Se un contatto del vertice è dal lato sbagliato, spingono solo quelli (la loro media) e in quel sotto-passo nessun bit del vertice viene ripreso. Perché: accanto al triangolo attraversato il vertice è dietro anche i piani dei vicini; i loro bordi lo spingerebbero più dentro e imparerebbero il lato sbagliato. Test: `gone_through_next_to_an_edge_only_that_triangle_pushes`.
4. **"Telo spinto a 1 m/s" si prova a `TOUCH_REFRESH` 10; con 30, a 0,5 m/s.** Perché: la lista regge una velocità di chiusura di `(reach − thickness) / (refresh·dt)` = 0,6 m/s a 30 sotto-passi, 1,8 m/s a 10; una coppia fuori raggio a un rinnovo non deve essere già oltre al successivo. Vale anche per lo scorrimento lungo l'altro telo. Misurato: a 1 m/s con rinnovo 30 il telo passa da 3 distanze di partenza su 3 (12,5, 14,5, 16 mm).

**Misure** (30 sotto-passi, Tela, rinnovo ogni 30, V1, `Colored`; `cargo test -p mou-sim --test cpu_touch -- --nocapture`).

| Caso | Con il contatto | Senza |
| --- | --- | --- |
| Due teli impilati sul piano (12 × 12 e 7 × 7 quadretti da 10 mm, caduta di 3 mm, 243 mm/s) | distanza minima 1,9949 mm; fermi (< 1 mm/s) dal passo 3; telo sopra a 1,9961 mm; 0 incroci a ogni passo (`Jacobi`: uguale) | minima 0,0000 mm |
| Telo su telo inclinato fissato, μ 0,4 | 10°: 0,00001 mm in 2 s; 20°: 0,0019 mm; 24°: 51,11 mm contro 50,65 (+0,9%); 26°: 97,09 contro 96,66 (+0,4%); 35° in 0,25 s: 75,59 contro 75,36 (+0,3%); minima 1,999 mm | — |
| Striscia a U (24 × 4, piega di raggio 6 mm) | minima 1,8729 mm; ferma dal passo 334 (5,6 s); estremità a 1,9645 mm sopra la metà a terra; 0 incroci | estremità a 0,0000 mm |
| Libro (rettangolo e settore 10 × 10, 150 mm, orlo del settore × 2, crescita 1,5 s, 2 s in tutto) | 0 coppie a ogni passo; minima 1,8991 mm; cucitura chiusa | 130 coppie al massimo, 103 alla fine |
| Spinta contro un muro fissato, da 5 / 12,5 / 14,5 / 16 / 23 mm; contro un muro fissato solo al bordo, da 12,5 / 14,5 | 1 m/s con rinnovo 10 e 0,5 m/s con rinnovo 30: non passa mai; minima 1,96–2,00 mm | — |
| 10.000 passi (6 × 6 e 2 × 2, 15 sotto-passi) | nessun NaN; minima 1,9835 mm; dopo il passo 1.000 al più 0,0019 mm/s | — |
| Cresta a 60°, vertice spinto 0,27 mm a sotto-passo (480 mm/s) | minima 1,889 mm; mai attraverso | — |

Cadute più alte sui teli impilati (sonda tolta): da 8 / 15 / 30 mm (396 / 542 / 767 mm/s) minima 1,992–1,996 mm e 0 incroci. Margini stretti contro la soglia di 1,8 mm: U 1,873, libro 1,899. Zero allocazioni a regime con rinnovo ogni 30, 10 e 1 sotto-passi, nei due schemi, e con V2. Proptest a 256 casi; fatti girare una volta a 30.000.

**Problema 1: V1 non lascia fermare due teli liberi.** Sul libro per 20 s (velocità media / massima in mm/s ogni 100 passi; sonda tolta, numeri qui):

| Variante | 100 | 200 | 300 | 400 | 500 | 600 | 800 | 1000 | 1200 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Senza contatto (100 coppie incrociate) | 13,1 / 45,9 | 4,9 / 17,6 | 2,8 / 16,4 | 1,0 / 4,8 | 0,2 / 0,9 | 0,1 / 0,4 | 0,0 / 0,1 | 0,0 / 0,0 | 0,0 / 0,0 |
| **V1** (AC-D1) | 41,5 / 120,5 | 17,2 / 110,9 | 18,8 / 64,5 | 7,3 / 19,5 | 12,3 / 47,0 | 8,3 / 34,0 | 9,2 / 38,6 | 7,8 / 24,3 | 7,9 / 35,7 |
| V1, pagina piatta fissata | 10,5 / 49,9 | 2,3 / 17,6 | 1,0 / 8,2 | 0,2 / 2,0 | 0,1 / 0,4 | 0,0 / 0,1 | 0,0 / 0,0 | 0,0 / 0,1 | 0,0 / 0,0 |
| **V2** (reazione sul triangolo) | 13,7 / 61,5 | 3,5 / 23,2 | 0,3 / 1,1 | 0,4 / 2,0 | 0,2 / 0,6 | 0,1 / 0,4 | 0,0 / 0,1 | 0,0 / 0,1 | 0,0 / 0,1 |

Con V1 anche a smorzamento 3/s resta a 15 / 50 mm/s; senza attrito a 15–96 / 72–282 (V2 senza attrito: 0,0 / 0,1 dal passo 900). Le spinte del contatto sono tutte sotto 0,05 mm a sotto-passo e nessun vertice passa attraverso: non è uno scatto, è che il telo che non riceve reazione è per l'altro un muro che si muove e non si lascia spingere. Contro il piano o contro un telo fissato V1 si ferma. Zero incroci in tutte le righe con il contatto. V2 sulle altre scene: impilati minima 1,960 e telo sopra a 1,9933 mm; U ferma dal passo 173 (contro 334); spinta: non passa, e il muro arretra (con V1 viene avanti). **Per T03:** la regola A4 (fermo entro 520 passi) dirà se sul capo succede; dove i teli pendono liberi (gonna sotto i fianchi, proprio dove si incrociano oggi) me lo aspetto. V2 è pronto nell'oracolo (`TouchTuning::reaction`; test `with_the_reaction_the_book_comes_to_rest`, `with_the_reaction_a_contact_keeps_the_momentum`). **Per T06, se entra V2:** è una dispersione (atomiche in virgola fissa); l'oracolo somma in `f32` nell'ordine dei vertici, quindi la parità andrà definita sulla quantizzazione dello shader.

**Problema 2: oltre il limite di velocità, contro la pelle il capo esplode.** Teli impilati sul piano, telo sopra lasciato cadere da 45 o 60 mm (939 / 1.085 mm/s), rinnovo 30: il telo attraversa quello sotto, il piano lo riporta alla sua quota, i due teli sono complanari e i lati presi lì sono rumore. V1: 20–40 m/s per tutti i 2 s, 8.000–11.000 coppie incrociate (numeri finiti). V2: resta aggrovigliato (390 coppie) a 0,3–1,5 m/s. Con rinnovo 10: fermo, 0 incroci. Nel vuoto (telo passato oltre un muro fissato) invece nulla: prosegue dall'altra parte. Quindi R7 ("un incrocio sfuggito resta") vale solo lontano dalla pelle. **Per T03:** A5 (spostamento massimo a passo contro il margine di 10 mm) è una condizione di sicurezza, non una misura senza soglia; proposta: `TOUCH_REFRESH` 10 di partenza (+14 dispatch a passo). Non provati: non fidarsi di una coppia che entra in lista già sotto lo spessore; prendere il lato di una coppia nuova da dove stava un rinnovo prima (posizione meno velocità relativa × intervallo); un tetto alla spinta per sotto-passo.

**Leve di T03 nell'oracolo.** Variante: `TouchTuning::reaction`. Anelli: `rings` di `skip_rows`. Rinnovo: `Contact::refresh`. Spessore × crescita: `TouchTuning::thickness_grows` (test `the_thickness_can_follow_the_growth`). Slot: `TouchUniforms::slots` fino a 16; per 24 va cambiata la costante `TOUCH_SLOTS`. V3 (spigolo–spigolo) non c'è.

**Controlli.** `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, `policy`, `assets`, `typegen`, `wasm` (check wasm32 del workspace): passano con `node scripts/check.mjs --quick`. Il passo `test` dello stesso comando si ferma su `mou-mesh --test body_place`, un file non tracciato di un altro autore (non toccato); i test di `mou-sim` del giro veloce, fatti girare a parte, passano tutti (27 binari). `cpu_touch` dura 3,7 s e `cpu_touch_no_alloc` 0,95 s in profilo dev a macchina libera (6–8 s e 2 s con altri autori che compilano): se superano la soglia del giro veloce vanno nella lista `SLOW` di `scripts/checks/test.mjs` (non toccato). Nessun benchmark criterion: l'oracolo non è sul percorso del frame (i budget di §7 sono delle passate GPU). `cpu_reference` e i test GPU non sono stati fatti girare (nessun file loro toccato).

**Non verificato.** Tutto su reticoli regolari di 10–12,5 mm, mai su una mesh del mesher né sul capo; solo Tela; pieghe strette (gomito, ascella) no; nessuna parità con la GPU; `TOUCH_KEEP`, `TOUCH_FLAT` e la media non hanno alternative misurate.

## Da AC-T03 — sonda sul capo vero (2026-12-09)

**In breve.** **Nessuna variante passa le regole A1–A4: scatta "se nessuna variante passa: all'utente".** Soglie non toccate, nulla scelto. Tre fatti:
1. **Sull'abito il contatto fa quello che deve:** da 338–419 coppie incrociate a riposo a **zero a ogni campione**, alle quattro taglie, con V1 e con V2; cuciture, pelle e ordito come oggi (A3 passa ovunque con V2).
2. **Sulla gonna a ruota e sul corpetto con manica restano incroci accanto alle cuciture** (A2): a riposo da 591 / 360 / 139 a 12 / 0 / 2 (ruota 38 / 44 / 54), in caduta fino a 28; sul corpetto-manica 44 otto coppie nei primi 0,75 s, poi zero. Quasi tutte sono coppie in cui **nessun vertice è entro lo spessore dell'altro triangolo**: uno spigolo ha passato uno spigolo (R2). È il caso della variante V3, che l'oracolo non ha.
3. **I capi non si fermano** (A4, R3): V1 non si ferma o si ferma oltre il 20% su sette capi su dieci; V2 su tre (abito 44, ruota 38 e 44). L'abito 44 con V2 non è fermo nemmeno a 20 s: sei vertici al fianco oscillano a 10–20 mm/s.

In più **A1 scatta su una posa**: `corpetto-manica` 54 parte con 14 coppie incrociate al giro manica. Le leve (`SKIP_RINGS` 2, spessore × crescita) peggiorano; rinnovo 5, 10 o 30 dà gli stessi incroci.

**Come si rifà.** `crates/mou-core/tests/touch_probe.rs`, un test per capo più `poses`:
`TOUCH_RUNS="off v1/r10 v2/r10" cargo test -p mou-core --release --test touch_probe -- --ignored --show-output --test-threads 4 abito_ ruota_ manica_ piega_ corpetto_`. `TOUCH_RUNS` elenca le corse di un capo, ognuna su un filo: `off`, `v1`, `v2`, poi le leve dopo `/` (`r<n>` rinnovo, `rings<n>`, `grow`, `slots<n>`, `reach<mm>`); `TOUCH_TWICE=1` rifà ogni corsa e confronta i byte; `TOUCH_SECONDS` cambia la durata (fuori regola). Ogni corsa stampa un blocco e una riga `ROW`. Tempi su CPU, a macchina carica: 60–180 ms a passo spento, 120–400 con il contatto a rinnovo 10; tre corse dell'abito 44 in 70 s.

**Configurazione** (quella del prodotto): 15 mm, diagonali uguali, 30 sotto-passi, cuciture una volta, compressione × 0,001, campo `SdfHalf`, capo di `pack_taped`, orli appesi (D80), Tela, 10 s dalla posa; spessore 2,0 mm, raggio 12 mm, 16 posti, un anello escluso. Il passo è `touch::step` scritto per esteso (stesse chiamate, stesso ordine), per vedere ogni rinnovo. Riposo come D81 (30 passi sotto 10 mm/s dopo la crescita). Incroci contati con `cross::crossings_each` alla partenza e ogni 15 passi, più a riposo e a 10 s. **Il documento golden dell'abito porta già forma 1 e agio 5:** "abito 44 con forma 1 e agio 5" è l'abito 44 golden (stessi 9.958 triangoli, stessa posa); alla 42 i due valori sono impostati a mano. **Controllo dell'attrezzo:** spento, l'oracolo CPU dà 338 e 342 coppie a riposo sull'abito 42 e 44, i conti di T01 sulla GPU, pezzo per pezzo (116 + 116 + 110). Due corse danno gli stessi byte (abito 44 e ruota 44, V1 e V2).

**A1 Posa: scatta su una posa su sedici.** `poses`: i cinque golden a 38, 44, 54 e l'abito 42. Quindici pose hanno zero coppie incrociate. **`corpetto-manica` 54: 14 coppie** (7 per lato, manica × corpetto lungo il giro manica, cucitura J; 6 senza un vertice entro lo spessore, 8 con uno), distanza minima 1,813 mm, 2 coppie sotto lo spessore. Per la regola torna all'architetto e si corregge la posa, non il contatto. Fatta girare lo stesso (ultima riga delle tabelle): gli incroci della posa si sciolgono nel primo mezzo secondo, con e senza contatto, e a riposo sono zero; le 2 coppie entrano in lista già sotto lo spessore, nessuna sotto metà. Distanza minima nella posa tra un vertice e un triangolo non escluso (un anello), a 38 / 44 / 54: `gonna-piega` e `corpetto-piega` oltre 12 mm; `gonna-ruota` 5,76 / 7,88 / 9,74; `corpetto-manica` 8,39 / 4,52 / 1,81; `abito` 8,25 / 6,94 / 8,75, e 7,91 alla 42. Con due anelli esclusi tutte oltre 12 mm tranne `corpetto-manica` 44 (6,78) e 54 (5,36). Candidati per vertice nella posa al più 9 (15 su `corpetto-manica` 54).

**A2, A3, A4** (rinnovo ogni 10 sotto-passi). "Incroci": il massimo ai 41 campioni di 0,25 s con il primo passo in cui compaiono, poi le coppie a riposo, o a 10 s se il capo non si ferma. "Passo di riposo": D81; "mai" con la velocità del vertice più veloce a 10 s; "sopra soglia" sono i passi dopo il riposo con un vertice oltre 10 mm/s.

| Capo | Oggi: incroci | V1: incroci | V2: incroci | Criterio 2 e regola 5 / 6 / 7: oggi · V1 · V2 (di V2: coppia più aperta / media, pelle, ordito del pezzo peggiore) | Passo di riposo: oggi · V1 · V2 | V1: A2 · A3 · A4 | V2: A2 · A3 · A4 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| abito 42 (forma 1, agio 5) | 342 (dal 30) / 338 | 0 / 0 a 10 s | 0 / 0 | sì · sì · sì (0,284 / 0,012 mm, 0,99 mm, +1,54%) | 324, 6 sopra soglia · mai (29,7 mm/s) · 325, 7 sopra soglia (+0%) | sì · sì · NO | sì · sì · sì |
| abito 38 | 429 (dal 30) / 419 | 0 / 0 | 0 / 0 | sì · sì · sì (0,684 / 0,016 mm, 1,56 mm, +1,64%) | 341 · 545 (+60%) · 325 (−5%) | sì · sì · NO | sì · sì · sì |
| abito 44 (= forma 1, agio 5) | 350 (dal 45) / 342 | 0 / 0 | 0 / 0 a 10 s | sì · sì · sì (0,220 / 0,010 mm, 1,57 mm, +1,49%) | 412 · 462 (+12%) · mai (10,2 mm/s) | sì · sì · sì | sì · sì · NO |
| abito 54 | 401 (dal 60) / 356 | 0 / 0 a 10 s | 0 / 0 | sì · sì · sì (0,185 / 0,009 mm, 1,48 mm, +1,41%) | 402 · mai (50,2 mm/s) · 367 (−9%) | sì · sì · NO | sì · sì · sì |
| gonna-ruota 38 | 601 (dal 30) / 587 | 26 (dal 90) / 12 a 10 s | 28 (dal 75) / 12 a 10 s | sì · sì · sì (0,170 / 0,003 mm, 1,47 mm, +0,23%) | 338, 2 sopra soglia · mai (38,7 mm/s) · mai (17,1 mm/s) | NO · sì · NO | NO · sì · NO |
| gonna-ruota 44 | 407 (dal 45) / 360 | 46 (dal 45) / 0 a 10 s | 3 (al 45) / 0 a 10 s | sì · sì · sì (0,315 / 0,006 mm, 1,54 mm, +0,27%) | 407 · mai (174,3 mm/s) · mai (56,2 mm/s) | NO · sì · NO | NO · sì · NO |
| gonna-ruota 54 | 196 (dal 60) / 140 | 2 (dal 240) / 2 | 2 (dal 240) / 2 | sì · sì · sì (0,048 / 0,002 mm, 1,52 mm, +0,19%) | 398 · 582 (+46%) · 382 (−4%) | NO · sì · NO | NO · sì · sì |
| corpetto-manica 44 | 42 (dal 15) / 20 | 8 (al 15 e al 45) / 0 | 8 (2 al 15, 8 al 45) / 0 | sì · NO (regola 7: fermo in 6,8 s, oltre 5) · sì (0,226 / 0,005 mm, 0,85 mm, −0,12%) | 230, 6 sopra soglia · 408 (+77%) · 222 (−3%) | NO · NO · NO | NO · sì · sì |
| gonna-piega 44 | 0 / 0 | 0 / 0 | 0 / 0 | sì · sì · sì (0,190 / 0,008 mm, 1,42 mm, +0,42%) | 392 · 392 · 392 | sì · sì · sì | sì · sì · sì |
| corpetto-piega 54 | 0 / 0 | 0 / 0 | 0 / 0 | sì · sì · sì (0,217 / 0,010 mm, 1,49 mm, −0,10%) | 130 · 130 · 130 | sì · sì · sì | sì · sì · sì |
| corpetto-manica 54 (fuori elenco: la posa di A1) | 23 (dalla posa) / 0 | 14 (nella posa) / 0 | 14 (nella posa) / 0 | sì · sì · sì (0,225 / 0,005 mm, 0,75 mm, +0,01%) | 236 · 204 (−14%) · 239 (+1%) | NO · sì · sì | NO · sì · sì |

`gonna-piega` e `corpetto-piega` non hanno strati a contatto (nessun candidato, o cinque al più): con il contatto sono identici a oggi. Regola 5 sulle gonne con V2: bordo 610,3 di 599,9 / 730,3 di 720,5 / 950,4 di 941,7 mm, quota entro 0,6 mm, lunghezza +0,29–0,38%, zero triangoli oltre il 20%. Regola 7: fondo × 1,000.

**A5** (scritti; rinnovo 10 salvo dove detto).

| Capo | Spostamento massimo di un vertice in un passo, mm: crescita / dopo (V2) | Tra due rinnovi a 10, mm | Candidati per vertice, massimo / 99°: V1 · V2 | Vertici oltre i 16 posti: V1 · V2 (il più vicino lasciato fuori, mm) | Coppie entrate in lista sotto lo spessore / sotto metà: rinnovo 10 · rinnovo 30 | Distanza minima tra strati a riposo, mm: oggi · V1 · V2 |
| --- | --- | --- | --- | --- | --- | --- |
| abito 42 | 11,84 / 2,68 | 9,16 | 17 / 16 · 17 / 16 | 13 · 11 (10,87 · 10,73) | 0 / 0 · 0 / 0 | 0,194 · 1,971 · 1,980 |
| abito 38 | 15,92 / 4,37 | 9,15 | 19 / 11 · 16 / 11 | 1 · 0 (11,73 · —) | 0 / 0 · 0 / 0 | 0,018 · 1,846 · 1,997 |
| abito 44 | 12,19 / 4,13 | 6,52 | 18 / 16 · 17 / 15 | 7 · 2 (10,69 · 10,82) | 0 / 0 · 0 / 0 | 0,023 · 2,000 · 1,987 |
| abito 54 | 16,28 / 6,02 | 6,74 | 16 / 10 · 16 / 10 | 0 · 0 | 0 / 0 · 0 / 0 | 0,008 · 1,967 · 1,961 |
| gonna-ruota 38 | 9,85 / 2,80 | 3,81 | 19 / 12 · 15 / 11 | 2 · 0 (11,39 · —) | 0 / 0 · 12 / 0 (V2, in crescita) | 0,002 · 1,921 · 1,928 |
| gonna-ruota 44 | 11,56 / 3,98 | 4,48 | 23 / 15 · 17 / 16 | 15 · 10 (10,52 · 11,28) | 0 / 0 · 0 / 0 | 0,003 · 0,486 · 1,964 |
| gonna-ruota 54 | 8,48 / 3,95 | 3,53 | 16 / 10 · 16 / 10 | 0 · 0 | 0 / 0 · 0 / 0 | 0,073 · 1,980 · 1,982 |
| corpetto-manica 44 | 15,82 / 1,02 | 11,96 | 16 / 10 · 15 / 10 | 0 · 0 | 0 / 0 · 0 / 0 | 0,118 · 4,212 · 4,864 |
| gonna-piega 44 | 11,66 / 2,70 | 4,61 | 5 / 1 · 5 / 1 | 0 · 0 | 0 / 0 · 0 / 0 | 7,291 · 7,291 · 7,291 |
| corpetto-piega 54 | 11,10 / 0,20 | 7,70 | 0 / 0 · 0 / 0 | 0 · 0 | 0 / 0 · 0 / 0 | > 12 · > 12 · > 12 |
| corpetto-manica 54 | 15,69 / 1,21 | 11,94 | 15 / 9 · 15 / 10 | 0 · 0 | 2 / 0 (nella posa) · 2 / 0 (nella posa) | 5,119 · 5,044 · 5,123 |

- **Spostamento a passo contro il margine di 10 mm.** In crescita (passi 5–20) un vertice fa da 8,5 a 16,3 mm in un passo: oltre il margine su nove capi su undici. Per la regola del piano: **`TOUCH_REFRESH` 10**. Dopo la crescita 0,2–6 mm con V2 (10,8 con V1 sulla ruota 44, che non si ferma). A rinnovo 10 lo spostamento tra due rinnovi è 3,5–9,2 mm; **11,96 mm sul `corpetto-manica`**, nei primi dieci sotto-passi dalla posa (a rinnovo 5: 9,4).
- **Rinnovo 30 sulla caduta vera:** nessuna esplosione e gli stessi incroci del rinnovo 10 su tutti i capi; una sola lista in ritardo (ruota 38, V2: 12 coppie entrate sotto lo spessore in crescita, nessuna sotto metà). Cambia il riposo: abito 42 con V2 da 325 a 404 passi (+25%, fuori da A4), abito 54 con V2 fermo a 356 ma con 5 passi sopra soglia dopo. A rinnovo 10 **nessuna coppia entra mai in lista sotto lo spessore** (zero in tutte le corse di V1 e V2, leve comprese), tranne le 2 della posa incrociata.
- **Candidati:** massimo 15–23, 99° percentile al più 16; oltre i 16 posti al più 15 vertici (V1) e 11 (V2), e il triangolo più vicino lasciato fuori è sempre oltre 10,5 mm (gli ultimi 1,5 mm del raggio). La leva "24 posti" scatta alla lettera (massimo oltre 16) ma **non è stata provata**: vuole la costante `TOUCH_SLOTS`, in un file condiviso; le coppie rimaste incrociate non sono coppie lasciate fuori (sono tutte entro i posti o mai viste).
- **Distanza tra strati a riposo:** 1,92–2,00 mm con il contatto (1,846 sull'abito 38 con V1; 0,486 sulla ruota 44 con V1, che non è a riposo), contro 0,002–0,19 di oggi. Coppie sotto metà spessore a riposo: zero ovunque tranne quella corsa.

**Dove restano gli incroci** (V2, rinnovo 10; V1 uguale salvo dove detto). La sonda divide ogni coppia incrociata in: dentro gli anelli esclusi (il contatto non la vede mai), con nessun vertice entro lo spessore dell'altro triangolo, con uno.
- `gonna-ruota` 38: 28 al passo 90, **12 fissi dal passo 180**: ogni metà del dietro attraversa se stessa (12 + 16, poi 12 su una metà sola) lungo la cucitura del centro dietro (B), da 308 a 385 mm sopra l'orlo, cioè nel solco dei glutei dove D88 vedeva la vibrazione. 22 senza un vertice entro lo spessore, 6 con uno, zero dentro gli anelli.
- `gonna-ruota` 44: 3 coppie al solo campione del passo 45 (in crescita), davanti × dietro sulla cucitura del fianco (A), tutte senza un vertice entro lo spessore. Con V1: 46 al passo 45 e 14 al 60.
- `gonna-ruota` 54: 2 coppie dal passo 240 (a intermittenza, poi fisse dal 465): una per metà del dietro, su se stessa, non su una cucitura, 375–391 mm sopra l'orlo; senza un vertice entro lo spessore.
- `corpetto-manica` 44: 2 coppie al passo 15 e 8 al passo 45 (V1: 8 e 8), manica × corpetto sul giro manica (cucitura J, pezzi 2 e 1), 7 senza un vertice entro lo spessore; poi zero fino a 10 s (oggi 20 a riposo, pezzo 0 × maniche).
- Oggi, per confronto, le coppie sono 2/3 "con un vertice entro lo spessore" e 1/3 senza; sull'abito il contatto le toglie tutte.

**Riposo (A4).** Che cosa si muove ancora nell'ultimo secondo:
- abito 44, V2: 6 vertici al fianco (x ±227–251, y 627–656: la cucitura del fianco della gonna), ciascuno a 2,0–2,2 mm dal triangolo più vicino che può toccare, a 10–18 mm/s; mai più di 9 passi fermi di fila. **A 20 s è uguale** (17–22 mm/s, 19 vertici). Con V1 lo stesso capo si ferma al passo 462.
- `gonna-ruota` 44, V2: 415 vertici, 42 in più di metà dei passi, ai fianchi (x ±200–218), a 4–9 mm dal telo vicino e a 15 mm o più dalla pelle; il vertice più veloce resta tra 42 e 67 mm/s dal passo 210 senza calare, e a 20 s è ancora a 26–37 mm/s. Con V1: 1,4 m/s, 1.047 vertici (il telo sbatte).
- `gonna-ruota` 38, V2: 195 vertici, i più ostinati attorno al piano di simmetria vicino all'orlo, 17 mm/s a 10 s; **fermo al passo 988** (16,5 s). Oggi si ferma a 338.
- V1 non si ferma su abito 42 e 54 e sulle ruote 38 e 44, e si ferma tardi su abito 38 (+60%), ruota 54 (+46%), `corpetto-manica` 44 (+77%): è il problema 1 di T02 (il telo che non riceve reazione). A 20 s l'abito 42 con V1 è ancora a 15 mm/s.
- Con V2 passano A4: abito 38 (−5%), 42 (+0%), 54 (−9%), ruota 54 (−4%), `corpetto-manica` 44 (−3%), e i due capi senza contatti.

**Varianti e leve, nell'ordine del piano** (una alla volta, sulla base a rinnovo 10; massimo ai campioni / a riposo o a 10 s).
- **V1:** cade su A2 (ruote, manica 44), A3 (manica 44) e A4 (sette capi).
- **V1 + `SKIP_RINGS` 2:** peggio. Incroci anche sull'abito (38: 38 / 0; 42: 172 / 74), ruote 122 / 85, 182 / 166, 24 / 4, manica 44 55 / 37: compaiono coppie dentro gli anelli esclusi.
- **V1 + spessore × crescita:** abito 42 50 / 50, ruote 52 / 20, 75 / 0, 2 / 2, manica 44 11 / 0; abito 38 fermo al passo 599 (+76%).
- **V2:** cade su A2 (ruote, manica 44) e A4 (abito 44, ruote 38 e 44). A3 passa su tutti.
- **V2 + `SKIP_RINGS` 2:** abito 38 21 / 0 e 42 91 / 63, ruote 80 / 75, 84 / 0, 22 / 4, manica 44 29 / 20 (dal 30% al 100% dentro gli anelli esclusi). R4 non si è presentato: con un anello le coppie di cucitura restano entro 0,71 mm (soglia 1) e il colmo della manica chiude come oggi.
- **V2 + spessore × crescita:** abito 42 32 / 0 (38: zero, fermo a 343), ruote 30 / 12, 47 / 0, 2 / 2, manica 44 23 / 0. R1 non si è presentato: nessuna posa parte sotto lo spessore, tranne quella incrociata.
- **V2 + rinnovo 5** (ruote e manica 44): gli stessi incroci (28 / 12, 3 / 0, 2 / 0 a riposo e 1 a 10 s, 8 / 0); ruota 38 ferma al passo 522 (+54%).
- **V3 (spigolo–spigolo):** non c'è nell'oracolo.

**Che cosa fisserebbero i numeri, se si decide di proseguire** (non è una scelta: la regola d'arresto è scattata). Variante **V2** (A3 su tutti, A4 su sette capi su dieci contro tre di V1; nella tappa B è una dispersione con atomiche in virgola fissa, come scritto in T02). **Rinnovo 10** (A5: a 30 il margine è superato in crescita; +14 dispatch a passo). **`SKIP_RINGS` 1.** **16 posti.** **Spessore 2,0 mm fisso**, non × crescita. **Raggio 12 mm** (nessuna coppia entra tardi a rinnovo 10; non provati altri raggi).

**Che cosa va deciso** (dall'utente, con l'architetto).
1. **A2 sulle cuciture.** Le coppie rimaste sono del tipo che il contatto vertice–triangolo non vede. Strade: V3 nell'oracolo e sonda rifatta (è la terza variante del piano; non è provato che basti: 6 coppie su 28 sulla ruota 38 hanno un vertice entro lo spessore); oppure criterio "zero" letto solo a riposo e fuori da una fascia attorno alle cuciture (è spostare una soglia: non spetta a questo task).
2. **A4.** Con V2 tre capi non arrivano a riposo in 10 s, due nemmeno in 20: nel prodotto finirebbero al limite di D94c (20 s) con l'avviso, e il criterio 4 (abito 44 fermo in 5 s) cade. Causa non cercata oltre il dove: sull'abito 44 sono sei vertici sul bordo del contatto al fianco.
3. **A1.** La posa di `corpetto-manica` 54 incrocia al giro manica: task a sé sulla posa (R1), oppure regola letta "zero dopo la crescita".

**Non verificato.** Solo Tela, solo CPU (nessuna parità con la GPU), 10 s (20 s su quattro capi); 24 posti; raggi diversi da 12; V3; il perché del mancato riposo; se le 12 coppie della ruota 38 si vedono nell'immagine; le taglie fuori elenco (di `corpetto-manica` 54 solo perché la posa incrocia).

**Controlli.** `rustfmt` e `cargo clippy -p mou-core --test touch_probe -- -D warnings` puliti sul file della sonda; `node scripts/check.mjs --quick`: `policy`, `assets`, `wasm` passano; `fmt`, `clippy`, `test`, `typegen` cadono solo su file non committati di un altro autore (`mou-core/src/scene/sketch.rs`, `examples/make_sketches.rs`, `tests/sketch_plan.rs`, i tipi generati dello schizzo). Nessun benchmark: una sonda, non sul percorso del frame. Nessun file di `mou-sim` toccato.

## Da AC-T03 (seconda sonda) — V3 e attrito statico (2026-12-10)

**In breve.** **Ancora nessuna combinazione passa A1–A4: va all'utente.** Soglie non toccate, nulla scelto. Quattro fatti:
1. **Con V3 (spigolo–spigolo sopra V2) gli incroci spariscono: zero coppie a ogni campione su tutti e dieci i capi** (A2), e A3 passa su tutti. Ma solo se gli spigoli esclusi sono quelli che **condividono un vertice del capo cucito** (`EDGE_RINGS` 0): con l'anello di AC-D4 letto sugli spigoli la ruota 38 incrocia ancora (28 coppie).
2. **Il riposo (A4) non passa**, e l'attrito statico non lo cura: V3 passa A4 su 4 capi su 10, V3 + attrito statico (1 peso) su 4, (4 pesi) su 4; V2 da solo ne passava 7. L'abito 38 con V3 non si ferma in nessuna corsa.
3. **Dove non si ferma è la cucitura del centro dietro**: i vertici svegli non hanno nessun triangolo che possono toccare entro 24–27 mm, ma hanno **da 2 a 8 coppie di spigoli premute**. È il contatto spigolo–spigolo fra i triangoli attorno al vertice stesso, dove il telo si piega stretto sulla cucitura.
4. **Posa di `corpetto-manica` 54** (A1, 14 coppie incrociate): con V1 e V2 dal passo 0 le coppie **si sciolgono al primo passo**; con V3 **restano incrociate tutte e 14 per 10 s** (il lato preso da incrociati le tiene) e il capo non si ferma.

`TOUCH_SLOTS` 24: gli stessi numeri di 16, capo per capo. Lattice: il libro con V3 senza attrito statico non si ferma; con l'attrito statico sì.

**Che cosa c'è di nuovo nell'oracolo** (`mou-sim/src/touch.rs`, opzioni di `TouchTuning`; spente = i byte di prima: le righe `off` e `v2` della sonda sono quelle della prima sonda cifra per cifra).
- **`edges` (V3).** Contatto fra due spigoli *di traverso* (i due punti più vicini delle rette cadono dentro tutti e due, seno dell'angolo sopra `EDGE_ACROSS` 0,25), stesso spessore, lungo la normale comune; ogni estremo si sposta per la sua quota (Bridson, Fedkiw, Anderson 2002 §6). Lato ricordato come AC-D2 corretto in T02: segue finché gli spigoli non sono di traverso, è tenuto quando lo sono; di traverso dal lato sbagliato = passato, e torna indietro. Lista a parte: ogni coppia una volta, nella riga dello spigolo di indice minore, `TOUCH_SLOTS` posti, tabella propria sui punti medi. Correzioni raccolte per vertice nella stessa media di V2 (Jacobi, ordine fisso).
- **`stick` (attrito statico, in pesi del telo).** Il limite di Coulomb diventa μ·(profondità + `stick`·g·dt²) e vale anche per un contatto che tocca soltanto (entro `TOUCH_STICK_BAND` 0,1 spessori); un vertice spinto da qualcosa si muove solo per le spinte, le tenute valgono dove nulla spinge. Con 1 un telo tiene su un piano fino a tan(θ/2) = μ.
- **Test** (`cpu_touch.rs`, 37): due colmi che si incrociano — con i soli vertici incrociano al passo 19 senza che un vertice arrivi a meno di 2,780 mm da un triangolo, con gli spigoli mai (colmo su colmo a 2,000 mm); spigolo passato che torna; lato che segue attorno a un estremo; punti più vicini e lista contro la forza bruta (proptest, con 0, 1 e 2 anelli); piano inclinato a 30° e 40° fermo, a 50° scivola di 133,88 mm (esatto 133,53); libro con V2 + V3 + attrito statico fermo a 7 s (1,87 mm/s, distanza minima 1,988 mm), due volte gli stessi byte. `cpu_touch_no_alloc`: nessuna allocazione anche con spigoli e attrito statico.

**Quali spigoli escludere (AC-D4 letta sugli spigoli): tre letture, misurate** (V3, rinnovo 10; cadute su A2 · A3 · A4 su dieci capi, senza / con attrito statico 1).
| Lettura | Cadute senza | Cadute con | Che cosa resta |
| --- | --- | --- | --- |
| Un estremo dell'uno entro un anello di un estremo dell'altro (AC-D4 alla lettera) | 2 · 0 · 5 | 2 · 0 · 5 | ruota 38: 28 al massimo, 15 a 10 s (cucitura B; 21 senza un vertice entro lo spessore); `corpetto-manica` 44: 2 al passo 15 |
| Un estremo dell'uno entro un anello di tutti e due gli estremi dell'altro | 1 · 0 · 5 | 1 · 0 · 4 | `corpetto-manica` 44: 1 coppia a un campione |
| **Solo gli spigoli che condividono un vertice del capo cucito (0 anelli, come Bridson)** | **0 · 0 · 6** | **0 · 0 · 6** | nessun incrocio |

Nell'oracolo è rimasta la terza (`EDGE_RINGS` = 0; `Near::watch_edges` prende gli anelli, leva `erings<n>` della sonda). **È uno scostamento da AC-D4, da confermare con l'architetto:** con un anello restano ciechi gli spigoli di triangoli a due passi, ed è lì, accanto alla cucitura, che la ruota si piega attraverso se stessa. Due spigoli con un vertice in comune non sono mai di traverso.

**A2, A3, A4 con la lettura rimasta** (rinnovo 10, 16 posti, spessore 2,0 mm, raggio 12 mm; stessa configurazione e stesse soglie della prima sonda). Incroci: massimo ai 41 campioni / a riposo o a 10 s. Riposo: passo D81 e scarto su oggi; fra parentesi i passi dopo il riposo con un vertice oltre 10 mm/s; "mai" con la velocità a 10 s. A3 (criterio 2 e regola 5 / 6 / 7) passa in tutte le corse di tutti i capi.

| Capo | Oggi: incroci · riposo | V2: incroci · riposo | V3: incroci · riposo | V3 + statico 1: riposo | V3 + statico 4: riposo | A4: V2 · V3 · +1 · +4 |
| --- | --- | --- | --- | --- | --- | --- |
| abito 42 (forma 1, agio 5) | 342 / 338 · 324 (6) | 0 / 0 · 325 (7) | 0 / 0 · 401, +24% (30) | 453, +40% (22) | mai (12,9 mm/s) | sì · NO · NO · NO |
| abito 38 | 429 / 419 · 341 | 0 / 0 · 325 | 0 / 0 · mai (13,4 mm/s) | mai (10,4) | mai (24,1) | sì · NO · NO · NO |
| abito 44 | 350 / 342 · 412 | 0 / 0 · mai (10,2 mm/s) | 0 / 0 · 376, −9% (5) | 399, −3% | mai (23,7) | NO · NO · sì · NO |
| abito 54 | 401 / 356 · 402 | 0 / 0 · 367 | 0 / 0 · 394, −2% | 418, +4% (6) | 392, −2% (78) | sì · sì · NO · NO |
| `gonna-ruota` 38 | 601 / 587 · 338 (2) | 28 / 12 · mai (17,1 mm/s) | 0 / 0 · 419, +24% (53) | 409, +21% (3) | 527, +56% | NO · NO · NO · NO |
| `gonna-ruota` 44 | 407 / 360 · 407 | 3 / 0 · mai (56,2 mm/s) | 0 / 0 · 520, +28% | 450, +11% (2) | 537, +32% (3) | NO · NO · NO · NO |
| `gonna-ruota` 54 | 196 / 140 · 398 | 2 / 2 · 382 | 0 / 0 · 398, +0% (4) | 375, −6% | 372, −7% | sì · NO · sì · sì |
| `corpetto-manica` 44 | 42 / 20 · 230 (6) | 8 / 0 · 222 | 0 / 0 · 253, +10% (61) | 297, +29% (24) | 204, −11% (69) | sì · sì · NO · sì |
| `gonna-piega` 44 | 0 / 0 · 392 | 0 / 0 · 392 | 0 / 0 · 392 | 392 | 392 | sì · sì · sì · sì |
| `corpetto-piega` 54 | 0 / 0 · 130 | 0 / 0 · 130 | 0 / 0 · 130 | 130 | 130 | sì · sì · sì · sì |
| **Capi che passano A2 · A3 · A4** | 2 · 10 · 10 | 6 · 10 · 7 | **10 · 10 · 4** | 10 · 10 · 4 | 10 · 10 · 4 |  |

A4 è letta stretta come nella prima sonda: cade anche chi si ferma in tempo ma ha passi sopra soglia dopo il riposo dove oggi non ne ha (abito 44 e ruota 54 con V3, abito 54 e ruota 44 con statico 1). Letta solo sul tempo (+20%, abito 44 entro 520 passi) V3 cade su quattro capi (abito 42, abito 38, ruote 38 e 44) e V3 + statico 1 su quattro (abito 42, abito 38, ruota 38, `corpetto-manica` 44): non passa nemmeno così. L'attrito statico non va in un verso solo: a 1 peso sposta il riposo di V3 da −13% (ruota 44) a +17% (`corpetto-manica` 44) secondo il capo, e a 4 pesi tre abiti su quattro non si fermano.

**Altre misure con V3.** Distanza minima fra gli strati a riposo, dove si toccano, 1,95–2,00 mm (con V2 1,93–2,00). **Nessuna coppia di spigoli entra nella lista dopo la posa già di traverso sotto lo spessore, in nessuna corsa** (rinnovo 10 basta anche per gli spigoli); alla posa entrano già così 2 coppie su `corpetto-manica` 44 (non incrociano). Lista degli spigoli: da 4.626 a 17.982 spigoli (quasi tre per vertice), 10–94 mila coppie alla posa; righe piene con uno spigolo lasciato fuori: da 4 a 844, il più vicino lasciato fuori a 3,8–11,4 mm (sopra lo spessore). Lista dei vertici: al più 14 vertici oltre i 16 posti, il più vicino lasciato fuori a 10,3 mm o più. Costo sulla CPU, indicativo (macchina carica): un passo con V3 costa circa 1,6 volte V2 e 3–4 volte oggi; la lista degli spigoli è una seconda tabella e una seconda lista grande quasi tre volte quella dei vertici (non pesata sulla GPU).

**`TOUCH_SLOTS` 24** (costante cambiata solo per la prova, rimessa a 16; abito 42, 38, 44, ruote 38 e 44, V3 senza e con statico 1): **gli stessi incroci e gli stessi passi di riposo di 16, uno per uno** (401 / 453, mai / mai, 376 / 399, 419 / 409, 520 / 450); righe piene da 90 a 217, il più vicino lasciato fuori a 9,0–10,1 mm. 16 posti bastano.

**Dove non si ferma** (V3, ultimi 60 passi). Abito 38: 52 vertici, i più ostinati sei vertici cuciti del centro dietro della gonna (x ≈ +2, y 475–505, z ≈ −50; 17–26 passi su 60 a 18–19 mm/s), a oltre 30 mm dalla pelle; il triangolo più vicino che possono toccare è a 26,9–27,4 mm, ma hanno **2, 7 e 8 coppie di spigoli premute**. Ruota 38: lo stesso al centro dietro (x ≈ −2, y 496–511; triangolo più vicino a 24,5–24,9 mm, 2 e 7 coppie di spigoli premute) e due vertici accanto (4 coppie). Uno spigolo è lungo 15–21 mm: le coppie premute sono dunque fra spigoli dei triangoli attorno al vertice stesso, cioè il telo è piegato stretto sulla cucitura e i suoi spigoli si premono; con V2 quei triangoli sono nell'anello escluso e l'abito 38 si ferma al passo 325. Non è provato che sia l'unica causa: con le altre due letture gli stessi sei vertici dell'abito 38 restano svegli (a 39–44 mm/s), e l'abito 44 con V2 non si ferma al fianco, senza spigoli. La piega non è stata misurata (angolo), solo dedotta.

**Posa di `corpetto-manica` 54** (A1: 14 coppie incrociate al giro manica, contatto dal passo 0, `TOUCH_EARLY=1` conta a ogni passo).
- Oggi: 0 dopo il primo passo, poi fino a 34 nei primi 15 passi, 23 a 0,25 s, 0 da 0,5 s; riposo al passo 236.
- **V1 e V2: 0 dopo il primo passo e a ogni campione** (si sciolgono al primo passo come oggi, e con il contatto non ricompaiono). Riposo 204 e 239, A3 sì.
- **V3 (anche con statico 1): 14 a ogni passo e a ogni campione fino a 10 s.** Alla posa entrano 16 coppie di spigoli già di traverso sotto lo spessore (6 sotto metà): il lato è preso da incrociati e le tiene. Il capo non si ferma (15,6 e 22,6 mm/s), la regola 7 cade, strati a 1,74 mm. Con gli spigoli la posa va corretta prima (task a sé, R1), oppure il lato degli spigoli non va preso alla posa.

**Lattice.** Libro, V3 senza attrito statico: mai un incrocio, distanza minima 1,993 mm, ma **non si ferma** (5–10 mm/s in media e 54–98 al massimo per 10 s); con statico 1: 7,3 mm/s al massimo a 5 s, 1,5 a 6,7 s, 0,2 a 10 s; con statico 4: 4,7 a 5 s, 2,2 a 6,7 s. V2 da solo: 3,1 mm/s a 5 s. Con la lettura a un anello il libro con V3 si fermava anche senza attrito statico (3,7 mm/s a 5 s).

**Che cosa fisserebbero i numeri, se si decide di proseguire** (non è una scelta). **V2 + V3** con gli spigoli esclusi a 0 anelli (unica combinazione con A2 e A3 su tutti); rinnovo 10; 16 posti; spessore 2,0 mm fisso; raggio 12 mm. Attrito statico: nessun valore provato migliora A4 nel complesso.

**Che cosa va deciso** (dall'utente, con l'architetto).
1. **A4.** Con V3 gli incroci sono a zero, ma sei capi su dieci cadono sul riposo (quattro sul solo tempo) e l'abito 38 non si ferma in 10 s. Strade viste, nessuna provata: smorzare o escludere il contatto fra spigoli attorno alle cuciture chiuse a libro (dove si sveglia); spigoli solo fra maglie o pezzi diversi; oppure accettare un riposo più tardo (è spostare una soglia: non spetta a questo task).
2. **AC-D4 sugli spigoli:** confermare 0 anelli, o tenere un anello e accettare gli incroci della ruota 38.
3. **A1:** la posa di `corpetto-manica` 54 con V3 resta incrociata per sempre: correggere la posa diventa necessario, non solo dovuto alla regola.
4. **Costo sulla GPU di V3** (seconda lista, seconda tabella, dispersione su quattro estremi): non stimato qui; pesa su AC-T05 / tappa B.

**Come si rifà.** `TOUCH_RUNS="off v2/r10 v3/r10 v3/r10/stick1 v3/r10/stick4" cargo test -p mou-core --release --test touch_probe -- --ignored --show-output --test-threads 4 abito_ ruota_ manica_44 piega_ corpetto_`; la posa: `TOUCH_EARLY=1 TOUCH_RUNS="off v1/r10 v2/r10 v3/r10" … --exact manica_54`. Leve nuove: `v3`, `stick<g>`, `erings<n>`. Ogni corsa stampa la riga `EDGES` (coppie entrate, righe piene) e, per i vertici svegli, quante coppie di spigoli premono.

**Non verificato.** Solo Tela, solo CPU, 10 s; attrito statico solo a 1 e 4 pesi; `EDGE_ACROSS` e `TOUCH_STICK_BAND` non variati; perché la cucitura a libro non si ferma (solo il dove); V3 senza V2; due volte gli stessi byte sui capi con V3 (sul libro sì); le taglie fuori elenco.

**Controlli.** `node scripts/check.mjs --quick`: tutto passa (`fmt`, `policy`, `assets`, `clippy`, `test` con 160 test di integrazione su 204, `typegen`, `wasm`); `cargo clippy -p mou-core --test touch_probe -- -D warnings` pulito; `cpu_touch` 37 test (16 s nel profilo dei test), `cpu_touch_no_alloc`. Nessun benchmark: l'oracolo è su CPU e fuori dal percorso del frame.

## Da AC-T03c — terza sonda: perché non si ferma, e tre leve (2026-12-10)

**In breve.** **T03c non passa (C6): U1 va all'utente. Soglie non toccate, nessuna leva entra.** Quattro fatti:
1. **Diagnosi (C0): non è la classe saldata divisa.** Sull'abito 38 il contatto sposta un vertice cucito dal suo gemello di 0,1 µm a sotto-passo e la cucitura resta chiusa (0,2 µm al più). La piega sulla cucitura del centro dietro è **misurata: 6–8°**, cioè i due teli tenuti a 2 mm a una maglia dalla cucitura. Le coppie di spigoli che premono lì sono tutte **vicine agli estremi di tutti e due gli spigoli** (`s`, `t` a 2–3% da un estremo): è un vertice contro il suo speculare, visto come due rette. Sull'intero capo sono così dal 55 al 91% delle coppie che premono.
2. **Nessuna leva cura il riposo.** Sui sei capi che cadono: V3 0 su 6; L1 (0 e 0,5 mm) 1 su 6 e **la ruota 38 torna a incrociare** (13 e 3 coppie); L2 (0,3) 1 su 6; L3 + L2 1 su 6. L3 da sola e L2 a 0,15 non superano il caso minimo (C1). **L'abito 38 non si ferma con nessuna**, e con V3 a 20 s è ancora a 16–23 mm/s.
3. **Posa incrociata (C4): AC-D14 cade.** Con le coppie "in prova" su `corpetto-manica` 54 le coppie incrociate scendono da 14 a 2 e lì restano fino a 10 s; il capo non si ferma. Per la regola: AC-D14 ritirata, T14 blocca la tappa B.
4. **Numeri per U1 (C5).** Dal riposo a 10 s i capi **di oggi** si spostano già di 0,6–3,2 mm (cinque su dieci oltre 1 mm); con V3 otto capi restano in quella fascia, ma **abito 42 e 44 si spostano di 14,2 e 12,1 mm dopo il "riposo"**.

**Ordine delle leve.** Scritto prima di misurare: L3, L1, L2 (quello del piano). Dopo C0: L1 per prima (le coppie premute nella piega sono di livello 1), poi L2 (le coppie premono agli estremi), L3 per ultima (la classe non è divisa).

**C0, il libro** (V3, 0 anelli, senza attrito statico; 78,4 mm/s a 5 s, 160 vertici svegli).
- I vertici più svegli sono sul **bordo libero** delle pagine (x ≈ 150), non sulla cucitura, e non sono cuciti. Li muove solo il contatto degli spigoli: in media 5,9–7,2 µm a sotto-passo (contatti propri 0, reazioni 0,1), contro 26–29 µm del predittore.
- Le coppie che premono lì restano di traverso ma **si accendono e si spengono 3–6 volte in 60 sotto-passi**, a ±0,05 mm dallo spessore, con `s` / `t` = 0,97 / 0,01, 0,91 / 0,77, 0,75 / 0,85.
- I vertici della cucitura a 5 s non hanno contatto (nessuna coppia preme); piega sulla cucitura 50–72°.

**C0, abito 38** (V3, i due passi dopo i 10 s; sei vertici cuciti del centro dietro, x ≈ +2, y 475–505).
- **Classe divisa: no.** Correzione del contatto del vertice meno quella del gemello: 0,0–0,1 µm in media; apertura della coppia cucita dopo le cuciture 0,0, dopo il contatto e dopo la pelle 0,1 (0,2 al più).
- **Passate** (µm a sotto-passo, in media): predittore 3,3–4,0; deformazione 2,6–3,5; flessione 0,1–0,9; cuciture 0,3–1,2; contatto 0,0–0,1 (tutto dagli spigoli); pelle 0. In quei due passi i vertici scorrono lungo x a 3,4–5,0 mm/s, in crescita lenta: è una deriva, non un tremito a ogni sotto-passo.
- **Piega misurata:** 6,1–7,7° lungo gli spigoli della cucitura (ruota 38: 7,0–7,8°). 2 mm a 15 mm sono 7,6°: la piega è un cuneo tenuto aperto dal contatto degli spigoli alla prima maglia.
- **Coppie di spigoli** con un estremo sui vertici svegli: 50 in lista, 14 di traverso, **6 che premono**, in 12–60 sotto-passi su 60, accese o spente una volta al più. Tutte e sei: `s` e `t` a 0,02–0,03 o 0,98 (estremi di tutti e due), seno 0,68–0,72, altezza ±1,999–2,002 mm.
- **Su tutto il capo** (60 sotto-passi): 92,5 coppie premono a sotto-passo, 84,5 entro il 5% da un estremo di tutti e due; 0,6 coppie a sotto-passo cambiano fra premere e no. Altri capi con V3: abito 42 59 (40 agli estremi di tutti e due), abito 44 70 (60), ruota 38 132 (73), ruota 54 21 (12), `corpetto-manica` 44 2 (0).
- **Con le coppie di livello 1 a spessore 0 (L1) gli stessi sei vertici oscillano di più** (54 passi su 60 a 38–41 mm/s) **e dal contatto non ricevono nulla** (0,0 µm): sono trascinati (predittore 7,3, deformazione 3,3). Chi li muove è altrove.
- **Dove il contatto lavora di più** (V3, µm a sotto-passo): abito 38, contatti propri 6,6–8,8 sui vertici cuciti dei fianchi (x ±154, y 492), fermi a 1 mm/s; abito 42, spigoli 17–34 al centro dietro sotto la vita (y 811–870), fermi; **ruota 38, spigoli 370–730 sui vertici cuciti del centro dietro alla vita (y 838–867), fermi a 0,0 mm/s**: il contatto li sposta di 0,7 mm a ogni sotto-passo e le cuciture li riportano indietro.

**Verdetto.** *Classe divisa*: no. *Coppie premute nella piega*: sì, misurate (cuneo di 6–8°, e alla vita della ruota 38 una lotta ferma fra contatto e cucitura); ma rese inerti (L1) il capo non si ferma lo stesso. *Coppie che si accendono e spengono*: sul libro sì (bordo libero), sui capi poco (0–1 coppia a sotto-passo). *Altro*: il tratto comune è che il contatto fra due spigoli lavora quasi sempre **agli estremi di tutti e due**: i due teli attorno a una cucitura sono maglie speculari (le pagine del libro, la stessa griglia), ogni vertice ha davanti il suo speculare a uno spessore, e ogni coppia di spigoli che esce dai due è "di traverso" per il 2–3% della lunghezza, lungo la normale comune delle due rette e non lungo la direzione fra i due vertici. La causa del moto non è localizzata oltre questo: i vertici svegli sono trascinati.

**C1, il libro con le leve** (criterio di `with_the_reaction_the_book_comes_to_rest`: sotto 5 mm/s a 5 s, mai incrociato, mai sotto 1,8 mm; rinnovo 10).

| Corsa | A 5 s | Distanza minima | C1 | Dopo |
| --- | --- | --- | --- | --- |
| V2 | 3,06 mm/s | 1,960 mm | sì | 0,4 a 10 s |
| V3 | 78,42 | 1,993 | NO | 58,8 a 10 s |
| V3 + L3 (classe come un punto) | 5,07 | 1,992 | **NO, per 0,07 mm/s** | 0,9 a 6,7 s |
| V3 + L1 a 0 mm, e a 0,5 mm | 3,73 | 1,990 | sì | 0,2 a 10 s (le due danno gli stessi numeri) |
| V3 + L2 a 0,15 | 7,48 | 1,887 | NO | 0,6 a 10 s |
| V3 + L2 a 0,3 | 2,79 | 1,940 | sì | si risveglia: 9,7 a 6,7 s |
| V3 + L3 + L2 a 0,15 | 3,53 | 1,931 | sì | si risveglia: 7,3 a 6,7 s |
| V3 + L1 + L3 | 3,73 | 1,990 | sì | uguale a L1 |
| V3 + L1 + L2 | 10,88 | 1,948 | NO | |
| V3 + AC-D14 | 78,42 | 1,993 | NO | uguale a V3: nessuna coppia in prova |

Solo sul libro, per scegliere la combinazione: L2 a 0,5 (5,01, NO) e L3 + L2 a 0,3 (7,35, NO). **L2 a 0,5 è un terzo valore, oltre il tetto di due (C3): non è andato sui capi.** Il libro legge un istante e sta attorno alla soglia (2,8–7,5 mm/s) per ogni piccola variazione: come cancello distingue V3 dal resto, non le leve fra loro.

**C2, i sei capi che cadono** (rinnovo 10; passo di riposo e scarto su oggi, fra parentesi i passi sopra soglia dopo il riposo; "mai" con la velocità a 10 s). A2: zero incroci a ogni campione in tutte le corse tranne dove è scritto; A3 passa in tutte.

| Capo | Oggi | V3 | L1 a 0 mm | L1 a 0,5 mm | L3 + L2 a 0,15 | L2 a 0,3 |
| --- | --- | --- | --- | --- | --- | --- |
| abito 42 | 324 (6) | 401, +24% (30) NO | 324 (7) sì | 331, +2% (10) sì | 319 (33) sì | 319 (37) sì |
| abito 38 | 341 | mai (13,4) | mai (14,5) | mai (16,8) | mai (20,7) | mai (23,7) |
| abito 44 | 412 | 376 (5) NO | 592, oltre 520 NO | mai (35,0) | 386 (6) NO | 366 (59) NO |
| `gonna-ruota` 38 | 338 (2) | 419, +24% (53) NO | mai (18,5); **incroci 13 / 3 a 10 s** | mai (31,2); **incroci 3 / 1** | mai (67,6) | 451, +33% (23) NO |
| `gonna-ruota` 44 | 407 | 520, +28% NO | mai (5,7) | mai (19,2) | mai (19,3) | 594, +46% NO |
| `gonna-ruota` 54 | 398 | 398 (4) NO | 380 (1) NO | 382 (1) NO | 403 (9) NO | 403 (12) NO |
| **Passano A2 · A3 · A4** | | 6 · 6 · 0 | 5 · 6 · 1 | 5 · 6 · 1 | 6 · 6 · 1 | 6 · 6 · 1 |

Nessuna leva passa sui sei: i dieci non sono stati rifatti con le leve (C2). Stessi byte in due corse: abito 44 e ruota 44 con V3, sì. Tetto C3 usato: L1 due valori sui capi; L3 ferma a C1; L2 a 0,15 ferma a C1 e a 0,3 sui capi; una combinazione (L3 + L2) sui capi. L1 riapre gli incroci della ruota 38 perché le coppie di livello 1 sono proprio quelle che la prima lettura di AC-D4 escludeva: a spessore 0 o 0,5 non bastano a fermarle in caduta.

**C4, posa incrociata** (`corpetto-manica` 54 sulla posa di oggi, 14 coppie; `TOUCH_EARLY`).

| Corsa | Dopo i primi passi | Ai campioni | Riposo | A3 |
| --- | --- | --- | --- | --- |
| Oggi | 0 al primo, poi fino a 34 | 23 a 0,25 s, poi 0 | 236 | sì |
| V3 | 14 a ogni passo | 14 fino a 10 s | mai (15,6 mm/s) | NO |
| V3 + AC-D14 | 12, poi 8, dal passo 14 **2** | **2 fino a 10 s** | mai (36,4 mm/s) | NO |

Alla posa 16 coppie di spigoli entrano di traverso sotto lo spessore (6 sotto metà) e vanno in prova; le due che restano non sono state guardate una per una (ipotesi: coppie di spigoli di traverso a più di uno spessore, che prendono il lato da incrociate). **C4 cade: AC-D14 ritirata; T14 blocca la tappa B.**

**C5, numeri senza soglia** (10 s; spostamento di un vertice fra lo stato a riposo e la fine: massimo / 99° percentile).

| Capo | Oggi: spostamento | V3: riposo | V3: passi sopra soglia (velocità massima) | V3: spostamento | V3: vertici svegli negli ultimi 60 passi |
| --- | --- | --- | --- | --- | --- |
| abito 42 | 0,73 / 0,54 mm | 401 | 30 (17,2 mm/s) | **14,16 / 8,70 mm** | 0 |
| abito 38 | 3,17 / 0,88 | mai | — (13,4 a 10 s) | — | 52 |
| abito 44 | 0,60 / 0,46 | 376 | 5 (12,8) | **12,10 / 5,63** | 4 |
| abito 54 | 1,23 / 0,70 | 394 | 0 | 0,90 / 0,67 | 0 |
| `gonna-ruota` 38 | 1,40 / 1,24 | 419 | 53 (43,5) | 0,85 / 0,65 | 10 |
| `gonna-ruota` 44 | 0,92 / 0,63 | 520 | 0 | 0,59 / 0,43 | 0 |
| `gonna-ruota` 54 | 1,79 / 0,94 | 398 | 4 (12,4) | 1,45 / 0,91 | 1 |
| `corpetto-manica` 44 | 2,09 / 0,47 | 253 | 61 (23,3) | 1,84 / 0,31 | 1 |
| `gonna-piega` 44 | 0,92 / 0,69 | 392 | 0 | 0,92 / 0,69 | 0 |
| `corpetto-piega` 54 | 0,67 / 0,24 | 130 | 0 | 0,67 / 0,24 | 0 |

**Abito 38 a 20 s, V3:** mai a riposo; il vertice più veloce resta fra 16 e 23 mm/s dai 4 ai 20 s senza calare, 29 vertici svegli, al più 14 passi fermi di fila. Oggi a 20 s: spostamento dal riposo 4,22 / 1,83 mm.

Per la lettura (b) di U1 ("al più 1 mm fino a 10 s"): oggi stesso la supera su cinque capi su dieci (abito 38 e 54, ruota 38 e 54, `corpetto-manica` 44); con V3 la superano abito 42 e 44 di un ordine di grandezza, ruota 54 e `corpetto-manica` 44 come oggi, e l'abito 38 non si ferma.

**Che cosa c'è di nuovo nel codice** (spento = i byte di prima: le righe `off` e `v3/r10` sono quelle della seconda sonda cifra per cifra).
- `mou-sim/src/touch.rs`: `TouchTuning::welded` (L3), `graded` (L1, bit 29 della voce), `fade` (L2, `EDGE_FADE` 0,15), `trial` (AC-D14, bit 30); `refresh_tuned`; `substep_seen` mostra lo stato dopo ogni passata; `Near::watch_parts` tiene le tre somme del contatto (propri, reazioni, spigoli).
- `mou-sim/src/touch_trace.rs`: la traccia di C0 (correzioni per passata, apertura della coppia cucita, coppie di spigoli, angolo della piega).
- `mou-sim/tests/cpu_touch.rs` (41 test): le quattro leve sul reticolo, e la lista contro la forza bruta con i due bit. `mou-sim/tests/touch_book_probe.rs`: il libro leva per leva (`--ignored`).
- `mou-core/tests/touch_probe.rs`: leve `welded`, `graded<mm>`, `fade<parte>`, `trial`; `TOUCH_TRACE=1`; lo spostamento dal riposo.

**Che cosa va deciso** (dall'utente, con l'architetto).
1. **U1.** A4 com'è scritta non passa con V3, con o senza leve. La lettura (b) non passa nemmeno: l'abito 38 non si ferma, e abito 42 e 44 si spostano di 12–14 mm dopo il riposo di D81.
2. **AC-D14 è ritirata** (C4): con gli spigoli la posa va corretta (T14), che ora blocca la tappa B.
3. **Che cosa indica la diagnosi, non provato (tetto C3 raggiunto):** il contatto di due spigoli agli estremi di tutti e due è un contatto fra due vertici risolto lungo la normale sbagliata. Una strada è la distanza fra i due segmenti con i suoi punti e la sua direzione (Ericson §5.1.9, già in `apart2`) al posto della normale comune delle rette; L2 lo attenua soltanto. È un quarto tentativo: non spetta a questo task.

**Come si rifà.** Libro: `BOOK_RUNS="v3 v3/welded v3/graded0 v3/fade0.3" BOOK_TRACE=1 cargo test -p mou-sim --release --test touch_book_probe -- --ignored --nocapture` (`BOOK_WATCH="33,55"` per i vertici della cucitura). Capi: `TOUCH_TRACE=1 TOUCH_RUNS="off v3/r10 v3/r10/graded0 v3/r10/fade0.3 v3/r10/welded/fade" cargo test -p mou-core --release --test touch_probe -- --ignored --show-output abito_ ruota_`; posa: `TOUCH_EARLY=1 TOUCH_RUNS="off v3/r10 v3/r10/trial" … --exact manica_54`; 20 s: `TOUCH_SECONDS=20`.

**Non verificato.** Solo Tela, solo CPU; la traccia copre due passi dopo i 10 s (sull'abito 38 con V3 in una fase lenta: 3–5 mm/s); chi muove i vertici trascinati; L3 e L2 a 0,15 da sole sui capi (ferme a C1); le leve sui quattro capi che con V3 passano; stessi byte due volte con le leve; il costo.

**Controlli.** `node scripts/check.mjs --quick`: tutto passa (`fmt`, `policy`, `assets`, `clippy`, `test` con 159 test di integrazione su 206, `typegen`, `wasm`); `cpu_touch` (41 test) e `cpu_touch_no_alloc` (ora con tutte le leve accese) passano, fuori dal giro rapido; `cargo clippy -p mou-core --test touch_probe -- -D warnings` pulito. Nessun benchmark: oracolo e sonde sono su CPU e fuori dal percorso del frame.

## Da AC-T03d — quarta e ultima sonda: il contatto fra due segmenti (2026-12-16)

**Forma, scritta prima di misurare** (`TouchTuning::ends`, spenta di norma).

*Un'osservazione che corregge la premessa.* Quando la coppia è di traverso (i punti più vicini delle due **rette** cadono dentro tutti e due gli spigoli) quei punti sono anche i più vicini dei due **segmenti**, e `P − Q` è già lungo la normale comune: lì, anche a `s` = 0,02, "i punti veri e la loro direzione" sono ciò che si fa oggi. La differenza sta tutta oltre gli estremi: oggi la coppia smette di spingere appena `s` o `t` esce da 0–1 e resta ai vertici, che accanto a una piega sono ciechi (anello escluso 1, contro 0 degli spigoli). Di due vertici affacciati spingono così solo i pochi spigoli che per caso sono di traverso, ciascuno lungo la propria normale.

*Forma.* `C = |P − Q| − h`, con `P = a + s·u`, `Q = c + t·v` i punti più vicini dei due segmenti (Ericson §5.1.9) e la spinta lungo `(P − Q)/|P − Q|`, ripartita sui quattro estremi come oggi. Tutti gli spigoli di due vertici affacciati spingono allora lungo la retta fra i due.

*Continuità.* Quando `s` o `t` passa per 0 o 1, punti, direzione e distanza sono continui: i due regimi si raccordano da soli e **non serve nessuna soglia su `s` e `t`**. Resta la soglia di oggi sul seno (`EDGE_ACROSS` 0,25): gli spigoli affiancati restano fuori, perché i loro punti più vicini saltano da un estremo all'altro per un arrotondamento. Resta anche, come in ogni contatto, la media che cambia quando una coppia entra sotto lo spessore.

*Lato.* Una distanza non ha segno: una coppia passata verrebbe spinta ancora più in là. Ma `(P − Q)·n̂ = r·n̂` per qualunque punto delle due rette, quindi l'altezza dice il lato anche oltre gli estremi. Regola, la stessa dei triangoli: di traverso, o a meno di `TOUCH_KEEP` (0,5) spessori, il lato è tenuto, e dal lato sbagliato si torna lungo `σ·n̂` con `C = σ·r·n̂ − h`; più lontano il lato segue. `refresh` fa lo stesso. Di traverso non cambia un bit. Nessuna costante nuova.

*Rischio guardato prima* (pose e primi 2 s di caduta con V3, sei capi): oltre gli estremi potrebbero spingersi due spigoli vicini dello **stesso** telo, schiacciato all'inizio (D61). Non succede: mai sotto 2 mm nella stessa maglia (minimo 2,009 sull'abito 38, 2,573 sulla ruota 38).

**Esito: cade al secondo cancello, il libro (C1), per 1,12 mm/s. I capi non sono stati misurati. Soglie non toccate; la sonda si chiude qui.**

| Corsa (rinnovo 10) | A 5 s (soglia 5) | Incroci | Distanza minima (soglia 1,8) | C1 | Velocità massima a 1,7 · 3,3 · 5 · 6,7 · 8,3 · 10 s |
| --- | --- | --- | --- | --- | --- |
| V3 | 78,42 mm/s | 0 | 1,993 mm | NO | 70,9 · 97,5 · 78,4 · 93,8 · 53,7 · 58,8 |
| **V3 + `ends`** | **6,12 mm/s** | 0 | 1,982 mm | **NO** | 40,6 · 14,5 · 6,1 · 9,0 · 2,1 · 1,3 |

- **Primo cancello passato.** `cpu_touch` (44 test, tre nuovi: oltre l'estremo si separano lungo i punti più vicini, con la quantità di moto conservata; nessun salto attraversando l'estremo, sul lato giusto e da passati; lato tenuto da vicino, seguito da lontano, affiancati mai spinti) e `cpu_touch_no_alloc`. Leva spenta = byte di prima: libro con V3, 300 passi, senza altre leve e con tutte quelle di T03c, stessa impronta con il codice di 614dd98.
- **Che cosa cambia.** Il libro con V3 non si ferma mai; con `ends` si calma, ma più tardi del criterio (vertici svegli nell'ultimo secondo prima dei 5 s: 8 contro 160).
- **Chi è sveglio.** I tre seguiti (x ≈ 150, y da −119 a −149) sono sul bordo libero della pagina piatta e nei due passi dopo i 5 s dal contatto non ricevono nulla (0,0 µm; predittore 3,2–3,4, deformazione 3,0): è il lembo libero che oscilla. Nessun errore di implementazione trovato.
- **Secondo valore di soglia: non usato.** La forma non ha soglie sue, e T03c ha già scritto che attorno a 5 mm/s il libro si sposta fra 2,8 e 7,5 per ogni piccola variazione: un secondo tiro che passasse non direbbe nulla.
- **A4: nessun verdetto.** Il cancello ferma la sonda prima dei capi. Questo numero non dice né che l'abito 38 si fermerebbe, né che non lo farebbe.

**Nel codice resta**, spento, `TouchTuning::ends` (`touch.rs`: `closest_on_edges`, `beyond_ends`), con la leva `ends` nelle due sonde. Nulla entra nel prodotto.

**Come si rifà.** `BOOK_RUNS="v3 v3/ends" cargo test -p mou-sim --release --test touch_book_probe -- --ignored --nocapture`. La leva c'è anche per i capi (`TOUCH_RUNS="off v3/r10 v3/r10/ends"`), mai lanciata.

**Non verificato.** Tutti i capi con `ends` (A2, A3, A4, spostamento dal riposo); stessi byte in due corse con la leva; il costo (più coppie che spingono); la traccia di T03c conta come "premute" solo le coppie di traverso, non quelle oltre gli estremi.

**Controlli.** `cargo clippy -p mou-sim --all-targets` e `-p mou-core --test touch_probe` con `-D warnings` puliti; `node scripts/check.mjs --quick` passa. Nessun benchmark: l'oracolo è su CPU e fuori dal percorso del frame.

### I quattro capi, oltre il cancello (2026-12-16, su richiesta dell'utente)

Il cancello del libro resta non passato: questa è un'eccezione chiesta dall'utente per avere i numeri, a soglie ferme. Dieci secondi, Tela, CPU; "oggi" è senza contatto.

| Capo | Oggi: riposo | V3: riposo | V3 + `ends`: riposo | Passi sopra 10 mm/s dopo il riposo (oggi / V3 / `ends`) | Spostamento massimo dal riposo a 10 s (oggi / V3 / `ends`) | A4 con `ends` |
| --- | --- | --- | --- | --- | --- | --- |
| abito 38 | 341 | mai | **305, −11%** | 0 / — / 0 | 3,17 / — / 3,16 mm | **sì** |
| abito 42 | 324 | 401, +24% | 491, +52% | 6 / 30 / 0 | 0,73 / 14,16 / 8,45 mm | NO (tempo) |
| abito 44 | 412 | 376, −9% | 372, −10% | 0 / 5 / 1 (10,8 mm/s) | 0,60 / 12,10 / 5,31 mm | NO (un passo) |
| `gonna-ruota` 38 | 338 | 419, +24% | 446, +32% | 2 / 53 / 1 (41,2 mm/s) | 1,40 / 0,85 / 0,85 mm | NO (tempo) |

A2 (zero incroci a ogni campione) e A3 passano su tutti e quattro, con V3 e con `ends`; oggi a riposo le coppie incrociate sono 419, 338, 342 e 587. Le righe "oggi" e V3 ridanno i numeri di T03c.

**Verdetto: A4 cade, 1 su 4.** `ends` è la prima leva con cui tutti e quattro i capi arrivano al riposo, abito 38 compreso, e dopo il riposo si muovono meno che con V3; ma abito 42 e ruota 38 si fermano più tardi che con V3, e abito 42 e 44 continuano a scorrere di 8,4 e 5,3 mm. Non passa nemmeno la lettura (b) di U1 (al più 1 mm dopo il riposo). Il contatto non entra.

**Non verificato:** gli altri sei capi con `ends`; stessi byte in due corse con `ends`; la causa dello scorrimento lento di abito 42 e 44. Costo dell'oracolo su CPU: 105–134 ms a passo contro 97–127 di V3 (non dice il costo su GPU).

**Come si rifà:** `TOUCH_RUNS="off v3/r10 v3/r10/ends" cargo test -p mou-core --release --test touch_probe -- --ignored --exact --show-output abito_38 abito_42 abito_44 ruota_38` (81 s).

## Da AC-T14 — la posa del giro manica: la misura (2026-12-10)

**In breve. La causa indicata in AC-D15 non è quella: la spinta di `write` non c'entra.** Le 14 coppie incrociate di `corpetto-manica` 54 nascono dall'offset stesso: corpetto e manica posati sulla superficie di lavoro non si incrociano, ma all'ascella i loro triangoli sono a meno di un millimetro l'uno dall'altro, e appena ciascuno esce di 0,5 mm lungo la sua normale entra nell'altro. È la "seconda causa possibile" di AC-D15 (due pareti affacciate più vicine di due offset). Il difetto c'è anche alla 48, 50 e 52 (senza pelle). Il task si ferma qui (punto 1 del "fatto quando"): torna all'architetto. Nessun rimedio provato, `place.rs` non è stato toccato.

**La misura** (`sim_place_golden`, posa con il campo del prodotto come in `Worn::of`, vertici saldati dalle cuciture in una classe; riproduce le 14 coppie di T03c).

| | 38 | 44 | 54 |
| --- | --- | --- | --- |
| Vertici spostati da `write` (pezzi senza orlo appeso) | 0 | 2 (0,09 mm) | 11 (2,06 mm) |
| Coppie incrociate nella posa | 0 | 0 | **14** |
| di cui con un vertice spostato da `write` | — | — | 6 |
| Vertici delle 14 coppie, e quanti spostati | — | — | 24, **4** |
| **Coppie incrociate senza la spinta** (la posa di `place_piece`, senza pelle) | 0 | 0 | **14** |

Sugli altri quattro golden × 38 / 44 / 54 e sull'abito: zero coppie, con e senza la spinta.

**Per offset** (`the_armhole_crossings_by_offset`, `--ignored`: `place_piece` senza pelle, offset da 0 a 2 mm; distanza minima fra un vertice del corpetto e uno della manica non cuciti insieme):

| Offset, mm | 0 | 0,5 | 1 | 1,5 | 2 |
| --- | --- | --- | --- | --- | --- |
| 54: coppie | 0 | 6 | 12 | 14 | 14 |
| 54: corpetto–manica, mm | 4,75 | 4,70 | 4,86 | 4,54 | 3,69 |
| 44: coppie (corpetto–manica) | 0 (9,26) | 0 | 0 | 0 | 0 (6,29) |
| 38: coppie (corpetto–manica) | 0 (10,53) | 0 | 0 | 0 | 0 (8,40) |

**Le nove taglie** (stessa sonda allargata a mano, non nel commit; offset 0 e 2 mm, senza pelle): **`corpetto-manica` incrocia anche alla 48, 50 e 52** (16 / 20 / 14 coppie a offset 2, tutte corpetto × manica, x 166–183; a offset 0 nessuna; vertici corpetto–manica a 5,86 / 4,10 / 3,78 mm); 38–46 zero. `abito` zero coppie alle nove taglie. Il difetto non è della sola 54: comincia dove il vuoto all'ascella scende sotto i 6 mm circa.

Tutte le coppie sono fra il pezzo 1 (corpetto) e il pezzo 2 (manica), sette per lato, al fondo del giro manica (x ≈ ±188, y 1145–1166). Due vertici distano 4,7 mm, ma i triangoli fra loro (maglia da 15 mm) si sfiorano: la superficie di lavoro alla 54 è la forma con l'agio, sotto la pelle, e torso e braccio lì quasi si toccano. Le due normali non sono opposte (con l'offset la distanza fra i vertici prima cresce, poi cala): ogni telo esce di lato verso l'altro.

**Che cosa ne segue per il rimedio.** La forma (a) del piano (la spinta lungo la normale, fino al colmo del campo) non può bastare: senza spinta si incrocia lo stesso. La forma (b) ("dove un'altra parete è più vicina dell'offset, l'offset scende a metà del vuoto") è proprio per questa causa, ma la "parete" da guardare non è la pelle: è l'altro pezzo, o la superficie di lavoro dell'altra parte del corpo (qui sotto la pelle), e con un vuoto sotto il millimetro l'offset scenderebbe a pochi decimi. Da decidere con l'architetto: (b) contro la superficie di lavoro, (b) fra i pezzi già posati, o altro.

**Come si rifà.** `cargo test -p mou-core --release --test sim_place_golden -- --nocapture` (colonna "crossed"); `… the_armhole_crossings_by_offset -- --ignored --nocapture`.

**Non verificato.** Le taglie 40–52 con la pelle (la spinta di `write`): solo senza; l'abito 42 con forma 1 e agio 5; la distanza fra i triangoli (solo fra i vertici); la pelle vera fra torso e braccio a quella quota.

## Da AC-T05 (sonda delle atomiche) (2026-12-09)

**Esito: le atomiche reggono, non torna all'architetto.** `crates/mou-sim/src/shaders/cells.wgsl` (nella cartella degli altri shader del crate, così `wgsl_valid.rs` lo trova da solo): `cells_count` con `atomicAdd` per secchio (hash di `touch::bucket_of`, solo interi), poi somma prefissa esclusiva in tre dispatch come in §8 (blocchi da 256 con Hillis–Steele in memoria di gruppo, scansione dei totali in un'invocazione che scrive anche `cells[table]`, offset per secchio). `atomicLoad`/`atomicStore` nelle scansioni, nessun compare-exchange. Tre buffer di storage e un'uniforme; tabella azzerata con `clear_buffer`; una passata, quattro dispatch. Piombatura in `mou-sim/src/gpu/cells.rs`, non collegata al solutore.

- naga: valida (`wgsl_valid.rs`).
- Metal nativo (Apple M6, `tests/gpu_cells.rs`): 5.000 elementi casuali su tabelle da 1, 2, 64, 256, 4.096 e 65.536 secchi, uguali parola per parola al riferimento CPU, stessi byte in 10 giri; 40.000 aggiunte sullo stesso secchio; zero elementi; la parola oltre la tabella intatta.
- Chrome (Tint, adattatore "apple metal-3"): `apps/web/e2e/atomics.spec.ts` compila lo stesso file e lo esegue con WebGPU dalla pagina, stessi casi e 10 giri: uguale al riferimento, nessun errore di validazione. `npx playwright test e2e/atomics.spec.ts` in `apps/web`.

**Non verificato:** backend diversi da Metal (Vulkan, D3D12 e Tint su di essi); tabelle oltre 65.536; i tempi (nessun benchmark: la passata non è sul frame finché non entra `near`).

## Da AC-T04/T05/T06 — il contatto sulla GPU (2026-12-22; `5fa067a`, `62a801f`, `c15c1d7`, `029b13b`, `eb8e606`, `33ceba0`, `becd5b3`, `27e5beb`)

**Esito: il contatto dell'oracolo (`TouchTuning::GPU`: V3 + spigoli + `ends`, rinnovo 10) gira in WGSL; le liste sono quelle della CPU bit per bit, le passate entro la tolleranza del solutore. Spento nel prodotto: `app.rs` non è toccato. Il costo è sopra il budget (sotto): lo decide T08.**

**T02b (`5fa067a`).** L'oracolo somma le correzioni sparse in virgola fissa (1/65536 mm, taglio a ±16 mm, i32 che avvolge) come farà la GPU con le atomiche: leva `fixed`. Contro la somma in virgola mobile: 7,63e-6 mm al più. Sonda sull'abito: zero coppie incrociate in ogni campione; quiete al passo 305 senza `fixed` e 306 con sulla 38, 372 e 401 sulla 44.

**T04 (`62a801f`).** `pack::pack_touch` (da chiamare dopo `pack`, solo per chi vuole il contatto): CSR delle esclusioni per vertice, `edge_ends` (due estremi e le loro classi saldate; le classi stanno lì e non in `RestVertex.pad`, che resta libero), `TOUCH_PASSES` (nove passate, al più 8 buffer di storage: lo controlla `tests/pack.rs`). `sim/pack_touch_25k`: **10,4 ms misurati a macchina carica** (load 26; `sim/pack_25k` nello stesso giro 6,26 ms contro 1,93 di base, cioè tutto circa 3× più lento) contro un budget provvisorio di 6 ms: **da rimisurare a macchina ferma**, nessuna base registrata.

**T05, la tabella e le liste (`c15c1d7`, `eb8e606`).** Una sola tabella hash con due sezioni uguali (triangoli per cella del baricentro, spigoli per cella del punto medio); `cells.wgsl` ha un'entrata in più, `cells_fill`, e gli elementi con `w < 0` non entrano. Un rinnovo sono 8 dispatch (`touch_items`, conta, tre di scansione, riempi, `near`, `near_edges`).

La parità al bit delle liste ha chiesto tre tentativi:

1. Port diretto: righe dei vertici uguali, righe degli spigoli diverse nell'1–3 % (Metal contrae `a*b + c` in FMA; denominatori di spigoli quasi paralleli; pareggi sul reticolo).
2. Barriera `ex(x) = bitcast(bitcast(x) ^ zero)` con `zero` letto dall'uniforme attorno a ogni operazione, prodotti scalari e vettoriali nell'ordine di glam: restano 1–20 righe per scena.
3. Divisione arrotondata correttamente (`div_e`: quoziente corretto con il resto esatto via `fma`, Boldo e Daumas 2003): **zero righe diverse** su tutte le scene e sull'abito.

| Scena | Voci dei vertici | Voci degli spigoli | Righe diverse |
| --- | --- | --- | --- |
| Teli impilati | 1024 | 4918 | 0 |
| Telo inclinato | 256 | 1050 | 0 |
| Piega a U | 700 | 3991 | 0 |
| Libro | 516 | 2117 | 0 |
| Due creste che si incrociano | 62 | 473 | 0 |
| Abito 44, posa (5401 vertici, 15353 spigoli) | 1712 | 88298 | 0 |
| Abito 44, dopo 30 passi di caduta sulla GPU | 559 | 68899 | 0 |

Stessi byte in 10 giri e con sezioni da 2 secchi e da 8 volte il solito; una riga da 3 posti tiene i più vicini.

**T06, le passate (`c15c1d7`, `33ceba0`).** `touch`, `touch_edges`, `apply_touch`: tre dispatch per sottopasso, fra le fettucce e la pelle; al più 6 buffer di storage. Le passate **non** usano l'aritmetica esatta (non decidono nessuna riga, e costava più del doppio: 1,8 → 0,8 ms a passo sull'abito).

| Scena | La passata sposta, mm | GPU − CPU, una passata | Dopo 10 sottopassi il contatto tiene, mm | GPU − CPU, 10 sottopassi |
| --- | --- | --- | --- | --- |
| Teli impilati | 0,0087 | 1,2e-6 | 0,174 | 2,3e-5 |
| Telo inclinato | 0,0031 | 1,4e-6 | 0,168 | 9,5e-6 |
| Piega a U | 0,0279 | 2,9e-6 | 0,523 | 7,7e-5 |
| Libro | 0,0252 | 0 | 1,137 | 1,1e-4 |
| Creste | 0,0423 | 0 | 1,115 | 1,5e-5 |

Tolleranze: 5e-5 mm la passata sola, 1e-3 mm i dieci sottopassi. Stessi byte in 10 giri (posizioni, velocità, liste, somme). Rinnovo 0 = i byte di `Solver::encode` di oggi, liste intatte. Nessuna allocazione in più nel passo (`gpu_solver_no_alloc`).

**Una differenza nota, non un errore.** Il lato (bit 31) di due spigoli affiancati nello stesso telo piatto è il segno di un numero che è zero a meno dell'arrotondamento: dopo una passata 2 righe di spigoli su 617 dei teli impilati hanno il lato opposto a quello dell'oracolo (39 dopo 10 sottopassi), nessuna sulle altre scene, nessuna dei vertici. Chi sta nelle righe è uguale; il test ammette l'1 % di righe di spigoli con lato diverso. Le posizioni restano entro la tolleranza (tabella sopra); che quelle coppie non spingano mai non è stato verificato a parte.

**Il collegamento (`029b13b`).** `Solver::encode_touching(encoder, bindings, plan, passes, touching: Option<Touching>, timestamp_writes)`; `Solver::encode` ha la firma di prima e passa `None`. `Touching { touch, bindings, refresh, age: &mut u32 }`: rinnovo prima della predizione quando `*age >= refresh`, poi l'età cresce di uno a sottopasso e passa da un passo all'altro. **Scostamento dal piano (§4):** l'interruttore non è in `Passes` ma in `Touching.refresh` (0 = spento), così `Passes` e i suoi usi non cambiano.

**Il costo, abito 44 sulla GPU** (Apple M6, Metal; `sim.solve` a 30 sottopassi, 420 passi di caduta con il calendario del prodotto; `gpu_touch_abito`, `--ignored`):

| | Mediana, ms a passo | 95°, ms |
| --- | --- | --- |
| Contatto spento | 1,52 | 2,7–3,6 |
| Contatto acceso, rinnovo 10 | **6,1** (6,4 a macchina carica) | 6,2–8,8 |
| Acceso, liste fatte una volta sola (solo le passate) | 2,35 | 2,4–4,1 |
| Un rinnovo da solo | 1,20 | — |

Cioè: passate dei sottopassi ≈ 0,8 ms a passo, tre rinnovi ≈ 3,7 ms. Del rinnovo (esperimenti tolti dopo la misura): tabella e giro delle celle ≈ 0,45 ms, spigoli ≈ 0,6 ms (di cui ≈ 0,37 l'aritmetica esatta), vertici ≈ 0,15 ms. **Il budget `gpu/sim_abito_fall` è 8 ms al 95° per i due passi di un frame: con il contatto sono ≈ 12 ms, fuori.** Sul reticolo da 50 mila vertici (`sim_solve --touch 10`): 5,0 → **27,3 ms** a 15 sottopassi, 8,5 → 42,1 a 30 (budget `gpu/sim` 8 ms). Memoria del contatto sull'abito: 2886 KB; 20 dispatch a sottopasso senza, +3 con, +8 a rinnovo.

**Incroci nella caduta dell'abito 44 sulla GPU** (ogni 60 passi): senza contatto 271 coppie al passo 60 e 342 dal 120 in poi; **con il contatto 0 a ogni campione**. Vertice più veloce alla fine 3,29 mm/s con il contatto, 5,98 senza (un giro solo).

**Leve per T08, non fatte:** un buffer dei punti medi scritto da `touch_items` (un caricamento per spigolo candidato scartato invece di tre; `near_edges` passa da 6 a 7 buffer); rinnovo più raro o a metà (vertici e spigoli a sottopassi alterni); una sfera per triangolo già pronta; `apply_touch` fuso con la passata seguente. La prova di scarto con la sfera prima del piede esatto (`CULL_SLACK`) è dentro: non ha dato un guadagno misurabile, la parità regge.

**Che cosa deve fare T07 (`ClothState`, `app.rs`).**

- Possedere 10 buffer di storage nuovi e 2 uniformi, dimensionati da `TouchCounts::of(&garment)`: `skip_offsets`, `skip_entries`, `edge_ends` (da `Garment::touch_bytes`), `near`, `edge_near`, `push` (servono anche `COPY_DST`), `items`, `cells`, `cell_items`, `block_sums`, più `TouchBlock` (48 byte) e `CellsParams`. Vedi `TouchBuffers` e, come modello, `tests/gpu_common/touching.rs`.
- Chiamare `pack_touch` dopo `pack` nell'impacchettamento del drappeggio.
- `Touch::new(device)` una volta; `Touch::bind` a ogni sincronizzazione dei buffer; `touch::write_block` quando cambiano capo o tessuto.
- `touch::clear` e `age = TOUCH_AGE_NEW` a capo nuovo e a "Rimetti addosso"; al risveglio le liste restano.
- Passare `Some(Touching { …, refresh: TOUCH_REFRESH_GPU oppure 0, age })` a `Solver::encode_touching`.
- `storage_buffers_needed()` / `check_limits` devono contare anche `TOUCH_PASSES` (massimo 8, come oggi); il controllo "troppo grande" deve coprire `TouchCounts::bytes`.

**Come si rifà.** `cargo test -p mou-sim --features gpu,test-util --test gpu_near --test gpu_touch -- --nocapture`; `cargo test -p mou-core --release --test gpu_touch_abito -- --include-ignored --nocapture`; `cargo run -p mou-sim --features gpu --release --example sim_solve -- --substeps 15 --touch 10`.

**Non verificato.** Chrome / Tint con gli shader nuovi (solo naga e Metal nativo; `atomics.spec.ts` copre `cells_count` e la scansione, non `cells_fill` né `ex` / `div_e`: su un altro backend la barriera potrebbe non bastare e le liste differire dall'oracolo di qualche riga, senza altri effetti noti); Vulkan e D3D12; `fma` di WGSL dove non è fusa davvero; le altre taglie e gli altri capi sulla GPU (solo abito 44); `gpu/sim_near_50k` come benchmark a sé; i tempi a macchina ferma (load 3–28 durante le misure); `sim/pack_touch_25k` a macchina ferma.

## Da AC-T08 — il costo del contatto sulla GPU (2026-12-22; `7b1f2d0`, `613bc97`, `cdbc1b3` e seguenti)

**Esito: abito 44 da 6,1 a 2,5 ms a passo di mediana, zero incroci e riposo sui sette capi provati. Il 95° resta circa 5,0 ms (il primo secondo e mezzo della caduta): due passi a frame stanno negli 8 ms di mediana (5,1), non al 95° (circa 10).** Solo `crates/mou-sim` e il mio test in `mou-core`; le firme date a T07 non cambiano.

| Abito 44, `sim.solve` a 30 sottopassi | Mediana, ms | 95°, ms | Un rinnovo, ms |
| --- | --- | --- | --- |
| Contatto spento | 1,52–1,55 | 2,7–2,9 | — |
| Prima (T06) | 6,1 | 6,2–8,8 | 1,20 |
| Leva 1: liste arrotondate come il backend | ≈ 5,2 (stima: 6,1 − 3 × 0,3; a macchina carica il minimo scende da 5,9 a 5,3) | — | 0,88–0,91 |
| Leva 1 + leva 2: rinnovo solo se il capo si è mosso | 2,57 (minimo 2,49) | 5,4 | 0,91 |
| + leva 3: i punti medi degli spigoli | 2,53 (minimo 2,49) | 5,1 | 0,84 |
| + il controllo della cella dopo lo scarto (`7a5a413`) | **2,54–2,58** (minimo 2,46) | **4,9–5,2** | 0,77 |
| Solo le passate dei sottopassi (liste fatte una volta) | 2,40 | 2,4–3,9 | — |

**Leva 1, l'aritmetica esatta fuori dal rinnovo.** `const EXACT: bool = false` in `touch.wgsl` e `touch_edges.wgsl`; `Touch::new` compila così, `Touch::exact` (aggiunta) compila con `true` e serve ai test che tengono le liste all'oracolo bit per bit (restano: scene del piano e abito 44). Le liste del prodotto sono tenute a: stessi byte in 10 giri e con ogni tabella; contro l'oracolo, righe degli spigoli in altro ordine fino al 23 % (72 su 316 nella piega a U; tolleranza dichiarata 30 %), con un altro insieme di voci o di lati fino all'1,9 % (tolleranza 3 %); righe dei vertici uguali tranne 2 su 36 nelle creste (solo l'ordine). Le posizioni dopo 10 sottopassi distano dall'oracolo quanto prima (2,3e-5 … 1,1e-4 mm).

**Leva 2, rinnovo quando serve, senza lettura dalla CPU.** Ai sottopassi in cui l'oracolo rinnova (ogni 10) la GPU guarda se un vertice è a più di `TOUCH_MOVED_MM` = 2 mm da dov'era all'ultimo rinnovo (`touch_moved.wgsl`, `moved_main`): se sì apre un cancello, cioè scrive i conteggi dei gruppi di lavoro in un buffer, e gli otto dispatch del rinnovo sono **indiretti** e li leggono da lì; se no leggono zero e non fanno niente. Poi `keep_main` tiene le posizioni e `close_main` chiude. Liste nuove (`age == TOUCH_AGE_NEW`) si fanno sempre (`force_main`). Deterministico: stessi byte in 10 giri. Perché 2 mm: una coppia fuori lista era oltre la portata (12 mm) e tocca allo spessore (2 mm), quindi con ogni vertice entro `m` servono `2 m` < 10 mm; dove le righe degli spigoli sono piene il più vicino lasciato fuori era a 6,6 mm (AC-T03d), quindi `2 m` < 4,6 mm. Non è mai più largo dell'oracolo, che fra due rinnovi lascia andare un vertice fino a 9 mm. I due buffer nuovi (posizioni dell'ultimo rinnovo, cancello da 144 byte) li crea `Touch::bind` e li possiedono i `TouchBindings`: `TouchBuffers` non cambia; `TouchCounts::bytes` li conta. `REFRESH_DISPATCHES` passa da 8 a 11. `Solver::encode_touching` ha la stessa firma.

**Leva 3, meno letture per candidato.** `touch_items` scrive il punto medio e la mezza lunghezza di ogni spigolo in un buffer dei `TouchBindings` (`middles`); `near_edges` scarta quasi tutto quello che una cella contiene con un solo caricamento, prima di leggere gli estremi. Le liste sono gli stessi bit (parità esatta invariata). `Buffer::Middles` aggiunto alla tabella `TOUCH_PASSES` (`touch_items` 6 buffer, `near_edges` 7; il massimo resta 8).

**Dove va il tempo adesso** (esperimenti tolti dopo la misura; presi prima dell'ultimo ritocco, che toglie 0,07 ms alle righe degli spigoli). Un rinnovo, 0,84 ms: tabella 0,04, righe dei vertici 0,24, righe degli spigoli 0,55, di cui 0,29 solo per scorrere i candidati delle 27 celle (circa tre milioni), 0,07 lo scarto sui punti medi, 0,19 il resto (distanza, lato, inserimento). Le passate dei sottopassi, 0,87 ms a passo: spigoli 0,59, vertici 0,21, `apply_touch` 0,07. Il controllo "si è mosso?" con i dispatch indiretti a vuoto: circa 0,15 ms a passo. Al 95° pesano i tre rinnovi dei passi veloci (finché il vertice più rapido supera 360 mm/s).

**Margine più largo** (provato e rimesso a 2 mm): con 4 e 5 mm zero incroci e riposo su tutti e sette i capi, 95° 4,7–4,8 ms. Guadagna poco e toglie il margine sulle righe piene: non adottato.

**Reticolo da 50 mila vertici** (`sim_solve --touch 10`): 27,3 → 18,0 ms a 15 sottopassi, 42,1 → 34,2 a 30 (senza contatto 5,0 e 8,5; budget `gpu/sim` 8 ms). Lì il telo ondeggia sempre e pesano le passate dei sottopassi: fuori budget.

**Verifica sui capi** (`the_garments_fall_without_crossing_and_rest`, `--ignored`: 600 passi, incroci a ogni secondo, riposo D81 = nessun vertice oltre 10 mm/s per 30 passi), con le due leve:

| Capo | Incroci nella posa | Incroci a ogni secondo, con il contatto | Riposo al passo | Senza contatto: incroci alla fine, riposo |
| --- | --- | --- | --- | --- |
| abito 38 | 0 | 0 | 305 | 425, 342 |
| abito 42 | 0 | 0 | 438 | 338, 325 |
| abito 44 | 0 | 0 | 362 | 342, 411 |
| gonna-ruota 38 | 0 | 0 | 412 | 591, 338 |
| pantaloni 44 | **6** | 0 | 227 | 0, 233 |
| tuta 44 | **6** | 0 | 221 | 0, 237 |
| abito-lungo 44 (10 224 vertici) | 0 | 0 | 465 | 542, 455 |

**Incrociano già nella posa:** `pantaloni` 44 e `tuta` 44, sei coppie ciascuno, tutte dentro lo stesso pezzo (0 nei pantaloni, 2 nella tuta), al cavallo: x = 0 e ±10, y = 730–734, z = 58–76 mm. Si sciolgono nel primo secondo di caduta, con e senza contatto. È un difetto della posa, non del contatto.

**La gonna a ruota 38 è al limite.** Con la sola leva 1 non arrivava al riposo in 10 s (corsa quieta più lunga 28 passi su 30, 20 mm/s negli ultimi due secondi), con le liste esatte al passo 457, con le due leve al passo 412. Sulle taglie 40 / 44 / 48 le due liste danno lo stesso riposo (369 / 369, 509 / 507, 432 / 433), e così l'abito lungo 40 (388 / 388). Non è l'arrotondamento in sé: è un capo che oscilla intorno alla soglia e una differenza qualunque sposta il passo. Da tenere d'occhio quando T07 accende il contatto.

**Non fatto, e perché.** Fondere `apply_touch` con la pelle: misurato, vale 0,07 ms a passo, e tocca lo shader del solutore. Saltare nelle passate degli spigoli le coppie lontane (0,59 ms a passo, la voce più grossa rimasta): cambia quali lati delle liste sono aggiornati a ogni sottopasso, cioè i byte che il test confronta con l'oracolo; va fatto con una tolleranza dichiarata e non c'era tempo. Meno candidati nelle righe degli spigoli (celle più piccole, o ordinare gli spigoli per cella): è ciò che resta al 95°.

**Per T07.** Niente da cambiare nelle chiamate. `Touch::bind` crea due buffer piccoli (non nel frame, come già detto); dopo un `bind` il primo controllo rifà le liste. `Touch::new` è il contatto veloce; `Touch::exact` solo nei test.

**`cpu_touch_no_alloc`.** Il conteggio è per thread (allocatore che conta in una `thread_local`): il thread del harness non entra più. 30 giri su 30 a macchina carica.

**Non verificato.** I tempi su capi diversi dall'abito 44 (l'abito lungo ha il doppio dei vertici); Chrome / Tint, Vulkan, D3D12 (dispatch indiretti compresi: solo Metal nativo e naga); il budget `gpu/sim_abito_fall` misurato dal runner headless (lo farà T07 quando il contatto è acceso); le taglie non elencate; macchina sempre carica (load 22–38), letture ripetute due volte.

## Da AC-T07 — il contatto nel prodotto (2026-12-22; `b23a823`, `d0f04ca`)

**Esito: acceso (`DRAPE_TOUCH`, D158). Zero coppie incrociate a riposo su dieci capi × nove taglie, dove prima erano fino a 758. Due capi su 90 non si fermano da soli: `abito-monospalla` 38 e 42. In Chrome l'abito 44 cade senza un frame oltre 17,5 ms ed è fermo in 4,0 s.**

**Che cosa c'è.** `gpu/contact.rs` (nuovo, privato): i dieci buffer, le due uniformi, i bind e l'età, posseduti da `ClothState`. `sync` li scrive e svuota le liste; `set_touch(queue, garment, fabric)` accende (capo nuovo, altro tessuto: le liste restano); `stop_touch` spegne; `delay_touch(passi)`; `touch_refused()` dice perché un capo cade senza. `encode_step` ed `encode_solve` ora vogliono `&mut self`. Nella scena due unità di lavoro in più dopo l'impacchettamento: `pack_touch` e il conto degli incroci della posa. `App::set_drape_touch` solo per test e misure.

**Un dispositivo che regge il capo ma non il contatto** (la lista degli spigoli è il buffer più grande): il capo cade senza, con un avviso nel log. Provato in `app_cloth` con un limite abbassato.

**La posa già incrociata (D159).** Al primo giro `corpetto-manica` 54 non si fermava e restava con 14 coppie: erano quelle della posa (AC-T14), che il contatto teneva. Ora quei capi aspettano tre passi. La finestra buona è 2–4 passi, misurata solo su `corpetto-manica` 48–54: T14 resta la cura vera.

**Riposo in passi, taglie 38–54, Tela, GPU** (`*` = fermato al limite di 1290):

| Capo | Senza contatto | Con | Coppie incrociate senza | Con |
| --- | --- | --- | --- | --- |
| `gonna-piega` | 384 · 392 · 376 · 344 · 360 · 400 · 376 · 376 · 376 | 384 · 392 · 376 · 344 · 360 · 400 · 376 · 376 · 376 | 0 · 0 · 0 · 0 · 0 · 0 · 0 · 0 · 0 | 0 |
| `corpetto-piega` | 120 · 152 · 128 · 128 · 536 · 120 · 120 · 1000 · 120 | 120 · 152 · 128 · 128 · 536 · 120 · 120 · 1000 · 120 | 0 · 0 · 0 · 0 · 0 · 0 · 0 · 0 · 0 | 0 |
| `gonna-ruota` | 336 · 352 · 328 · 408 · 408 · 352 · 368 · 360 · 400 | 408 · 368 · 368 · 504 · 456 · 432 · 360 · 408 · 376 | 591 · 523 · 331 · 358 · 309 · 294 · 295 · 292 · 139 | 0 |
| `corpetto-manica` | 192 · 168 · 216 · 224 · 240 · 192 · 216 · 208 · 224 | 192 · 200 · 224 · 200 · 200 · 192 · 208 · 240 · 224 | 0 · 74 · 36 · 20 · 92 · 0 · 0 · 0 · 0 | 0 |
| `abito` | 336 · 368 · 328 · 384 · 384 · 376 · 368 · 384 · 392 | 304 · 392 · 320 · 360 · 464 · 360 · 376 · 424 · 408 | 433 · 293 · 338 · 342 · 509 · 315 · 237 · 290 · 350 | 0 |
| `corpetto-manica-lunga` | 208 · 192 · 224 · 208 · 200 · 208 · 192 · 184 · 176 | 208 · 192 · 224 · 208 · 200 · 184 · 216 · 184 · 176 | 0 · 0 · 16 · 2 · 0 · 0 · 0 · 0 · 0 | 0 |
| `pantaloni` | 216 · 248 · 240 · 232 · 232 · 264 · 240 · 248 · 232 | 216 · 232 · 280 · 232 · 208 · 256 · 240 · 248 · 256 | 0 · 0 · 0 · 0 · 0 · 0 · 0 · 0 · 5 | 0 |
| `tuta` | 192 · 176 · 200 · 216 · 248 · 248 · 264 · 240 · 224 | 208 · 176 · 200 · 232 · 248 · 248 · 264 · 240 · 248 | 0 · 0 · 0 · 0 · 13 · 0 · 27 · 0 · 2 | 0 |
| `abito-lungo` | 448 · 448 · 424 · 448 · 416 · 496 · 520 · 520 · 496 | 416 · 384 · 440 · 408 · 424 · 488 · 512 · 768 · 456 | 367 · 208 · 415 · 546 · 758 · 12 · 0 · 132 · 122 | 0 |
| `abito-monospalla` | 344 · 376 · 360 · 320 · 368 · 368 · 360 · 376 · 360 | 1290* · 392 · 1290* · 424 · 296 · 304 · 344 · 360 · 336 | 169 · 182 · 171 · 270 · 258 · 180 · 253 · 168 · 218 | 0 |

**Aperto: `abito-monospalla` 38 e 42.** Al limite di D94c (21,5 s simulati, circa 11 s veri) un vertice va ancora a 68 e 26 mm/s; il prodotto li ferma lì. Senza contatto si fermavano a 344 e 360 passi, con 169 e 171 coppie incrociate. Causa non cercata: è del solutore (geometra).

**Chrome 159, Apple M6, macchina carica (load 22–47), `measure:fall`, abito 44**, con gli shader finali di T08 (`7a5a413`); fra parentesi il primo giro, con `19dc8cf` e una modifica allora in corso a `touch_edges.wgsl`:

| Caduta | Frame al 95° | Frame oltre 17,5 ms | `sim.solve` a frame, mediana / 95° | GPU a frame, 95° | Fermo dopo il clic |
| --- | --- | --- | --- | --- | --- |
| Prodotto (velocità 2) | 16,67 ms | 0 su 184 (0) | 8,5 / 14,5 ms (6,7 / 11,3) | 14,6 ms (11,6) | **3,89 s**, 368 passi (4,01) |
| Velocità 1 | 16,67 ms | 0 su 368 (0) | 5,6 / 9,7 ms (4,4 / 7,8) | 9,8 ms (8,0) | 6,99 s (7,08) |
| Maglia da 10 mm | 33,3 ms | 11 su 208 (14) | 12,6 / 24,0 ms (12,8 / 24,5) | 24,2 ms (24,7) | 4,53 s (4,66) |

La differenza fra i due giri non è spiegata: la GPU era condivisa con altri test. `gpu/frame` (14 ms) è quindi sul filo: 11,6 e 14,6. Il freno ai passi non è scattato in nessuna caduta: sempre due passi a frame (uno a velocità 1). Nativo (`headless --until-still`, due giri): `sim.solve` a frame 5,9 e 7,7 ms di mediana, **9,9 e 13,0 ms al 95°: oltre il budget `gpu/sim_abito_fall` di 8 ms**; `real/drape_rest_abito_44` 3,88 e 3,97 s (budget 5). Budget non toccati: decide T08.

**Tint.** `worn` e `cloth` passano in Chrome con gli shader finali, dispatch indiretti compresi; `examples` e `atomics` con quelli di `19dc8cf`. Nessun errore di sintassi, nessuno shader corretto.

**Allocazioni.** `Touch::bind` si chiama solo da `ClothState::sync`, e solo a una revisione nuova. Nel frame nessun buffer né bind group: `App` alloca quanto le stesse chiamate fatte a mano (`app_cloth_no_alloc`). La soglia di D101 resta com'è ed è ora del solo solutore; con il contatto il frame ha la sua, misura più 2% (1 631 blocchi in release, 9 917 in debug).

**Come si rifà.** `cargo test -p mou-core --release --test app_touch -- --nocapture`; la tabella: `… --test drape_golden -- --ignored --nocapture the_rest_without`; le immagini: `MOU_TOUCH_DUMP=<cartella> … --test app_touch -- --ignored` (viste: `out/prove/M7/contatto/`).

**`drape_scene`, la fetta da 6 ms.** `the_dress_is_built_in_slices_and_meshed_once` cade a tratti a macchina carica. Non dipende dalle due unità nuove (circa 1 e 2,5 ms da sole): stesso binario, sei giri alterni, oltre 6 ms 2 volte con e 3 volte senza. Da rivedere a macchina ferma.

**Non verificato.** Altri browser e altre schede video; tessuti diversi da Tela fuori da abito e corpetto con manica; tempi a macchina ferma; il difetto dichiarato in `docs/prova-addosso.md` ("il tessuto non si tocca da solo") è da togliere (T10).

## La presa con il mouse — solo `mou-sim` (2026-12-22; `b72d757`, `2e71235`, `d8e0d79`)

**Che cosa c'è.** `mou_sim::grab` (riferimento su CPU) e `mou_sim::gpu::grab` (GPU), shader `grab.wgsl` e `pick.wgsl`. Il vincolo è una passata sola a sotto-passo, subito dopo `predict`: `p += limita(k·peso·(bersaglio + scostamento − p), GRAB_STEP_MAX_MM)`, sommata anche in `disp` (così l'attrito la vede); stiramento, cuciture, pelle e contatto vengono dopo e hanno l'ultima parola. Costanti: raggio 30 mm sulla carta con peso `(1 − d²/R²)²`, al più 64 vertici, `k` = 0,1, 0,25 mm a sotto-passo (450 mm/s a 30 sotto-passi), bersaglio a 400 mm/s al più (`follow`). I vertici si scelgono sulla CPU con una visita dai tre vertici del triangolo colpito, limitata dalla distanza sulla carta: non legge le posizioni e non arriva alla copia specchiata. Gli scostamenti li misura la GPU (`seize_main`).

**La scelta del punto.** Tre dispatch (`encode_pick`): Möller–Trumbore su tutti i triangoli con `atomicMin` sui bit di `t`, poi il triangolo di indice più basso entro 8 ulp, poi una sola invocazione scrive `[triangolo, t, u, v]` in un buffer di 16 byte (`GrabBindings::result()`), da copiare e mappare come `sim.rest`. Il corpo non è nel raggio: se il manichino sta davanti al tessuto la presa prende lo stesso il tessuto dietro; l'app confronti `t` con il suo colpo sul corpo.

**Che cosa deve collegare `gpu/state.rs`** (non l'ho toccato):
1. un `Grab::new(device)` per dispositivo, accanto a `Touch`;
2. a ogni `sync` con revisione nuova, `Grab::bind(device, positions, disp, indices, vertices, triangles)` → `GrabBindings` (possiede blocco, lista, raggio, risultato: 5 buffer piccoli);
3. al clic: `write_ray(queue, &bindings, origin, direction)`, una passata con `grab.encode_pick`, copia di `bindings.result()` (16 byte) in un buffer `MAP_READ` e mappa asincrona come `sim.rest`; all'arrivo `hit_of(bytes) -> Option<PickHit>`;
4. con il colpo: `grab::select(&garment, &hit, &mut work, &mut list)` (`work` e `list` tenuti nello stato: nessuna allocazione dopo la prima), `write_list(queue, &bindings, &list)`, `anchor = origin + hit.t · direction`, bersaglio = `anchor`;
5. a ogni frame con la presa: `target = grab::follow(target, voluto, dt)`, `write_block(queue, &bindings, &GrabBlock::new(anchor, target, list.len() as u32))`, e `Solver::encode_grabbing(encoder, bindings, plan, passes, touching, Some(Grabbing { grab, bindings, seize }), timestamp)` con `seize: true` solo al primo passo della presa;
6. al rilascio `None`: `encode_grabbing(…, None, …)` è `encode_touching`, byte per byte e senza dispatch in più (`without_a_grab_the_step_is_the_step`). Il riposo va riarmato alla presa e al rilascio.

**Misure** (Apple M6, Metal, macchina carica).
- Scelta: 300 raggi su due teli, 192 colpi e 108 a vuoto, stesso triangolo della CPU in tutti, `t` entro 1e-3 mm.
- Passata: 5 passate, GPU contro CPU 6e-8 mm.
- Costo: `sim.solve` abito 44 con contatto, mediana 2,570 → 2,594 ms con la presa di 64 vertici (30 dispatch in più a passo).
- Telo appeso (20×20 quadri da 15 mm): bersaglio raggiungibile a 94 mm, il punto arriva a 4,3 mm in 120 passi; tirato 150 mm verso il basso, dove non può andare, cede: lato più lungo 1,07 della carta (1,24 nel primo caso).
- Abito 44, sei trascinamenti in 600 passi (bersagli a 150–400 mm in ogni direzione, anche dentro il corpo, cambiati a metà; vertici portati fino a 350 mm): mai NaN; lato più lungo 1,25 della carta (1,15 a riposo prima); dopo il rilascio cucitura più larga 0,22–0,31 mm (0,22 prima; limite 1 mm), nessun vertice nella pelle.

**Problemi aperti, dichiarati.** Su nove giri con semi diversi (`the_dress_dragged_about_eight_times`, ignorato, più il giro del test normale):
- **il riposo arriva in 5 su 9** (230–607 passi dopo il rilascio). Negli altri quattro (semi 1, 3, 7, 8) le godet della gonna dietro (x −110…170, y 477…900, z −144…−48 mm) continuano a ondeggiare a 40–90 mm/s, anche dopo 2400 passi. Non dipende dalle leve di T08: succede uguale con le liste esatte e con il rinnovo forzato. Senza contatto dopo il rilascio il capo si ferma (460 passi, ma con 189 incroci). È quindi il contatto che tiene vivo il moto in certe disposizioni delle godet, la stessa famiglia del caso marginale della gonna a ruota 38 di T08; la presa lo fa emergere perché cambia la disposizione, e dopo il rilascio non fa più nulla. Causa non trovata.
- **incroci a riposo: 0 in 8 giri su 9; 10 coppie in uno** (seme 4; 8 già al rilascio, quindi fatte durante la presa). Dove nascono non l'ho guardato.
- **Non è la violenza della presa.** Con trascinamenti miti (bersagli a 40–120 mm invece di 150–400, stessi semi) si fermano 3 giri su 8 e nessuno incrocia. Quindi basta spostare le godet perché il capo con il contatto possa non fermarsi più: il riposo della caduta (passo 362) non garantisce il riposo dopo una qualsiasi perturbazione. Nel prodotto vuol dire gonna che ondeggia a vista e simulazione che non si addormenta. Va cercato nel contatto (smorzamento o attrito fra le pieghe), non nella presa: prossimo passo proposto, la sonda di AC-T03c rifatta sulla GPU partendo dallo stato del seme 1.
- Con il bersaglio che salta senza `follow` (il prodotto non lo fa) due giri su due non si fermano; niente NaN, cuciture e pelle a posto, zero incroci.

**Non verificato.** Altri capi e taglie; il browser (gli shader passano naga, non Tint); la presa dentro `App` con il riposo e il freno ai passi; il tempo della scelta da sola; che cosa succede se la revisione cambia a presa in corso (i `GrabBindings` vanno rifatti e la lista riscritta).

**Come si rifà.** `cargo test -p mou-sim --features gpu,test-util --test grab --test gpu_grab -- --nocapture`; `cargo test -p mou-core --release --test gpu_touch_abito -- the_dress_dragged --include-ignored --nocapture`; il costo: `… -- the_fall_of_the_dress_with_the_contact_is_timed --ignored --nocapture`.

## L'ondeggiamento: il contatto restituiva velocità (2026-12-23)

**Diagnosi** (una leva alla volta, GPU, `abito-monospalla` 38 in caduta e abito 44 seme 1 dopo i trascinamenti):

| Leva | monospalla 38 (600 passi) | abito 44 seme 1 |
| --- | --- | --- |
| com'era | mai fermo, 89–137 mm/s | mai fermo |
| contatto senza attrito | mai fermo, 37–53 mm/s | fermo a 478 |
| correzione del contatto che non diventa velocità separante | fermo a 362 | fermo a 311–330 |

La causa principale è la prima candidata: la velocità si legge dallo spostamento del sotto-passo (D65) e la correzione del contatto ci entrava intera. Quando ripara più dell'avvicinamento del sotto-passo (coppia entrata in lista già sotto spessore, media di più contatti, lato mosso da un altro vincolo) la differenza esce come velocità separante: i due lati si staccano, ricadono, vengono rispinti. L'attrito contribuisce ma da solo non basta. Rinnovo forzato e liste esatte erano già esclusi (nota sopra).

**Rimedio** (`touch::settled`, `settle_main` in `apply_touch.wgsl`, `Touch::encode_settle`, `TouchTuning::inelastic`, acceso in `TouchTuning::GPU`): contatto perfettamente anelastico. `apply_touch` lascia in `delta` di quanto il contatto ha mosso ogni vertice (`d`); a fine sotto-passo, dopo la pelle e prima della velocità, una passata per vertice toglie dallo spostamento `clamp(c, 0, |d|)` lungo `d`, con `c` lo spostamento finale lungo `d`. La posizione tiene tutta la correzione. Nessun buffer nuovo, un dispatch in più a sotto-passo con il contatto; contatto spento = dispatch e byte di prima.

Due varianti scartate, misurate: il taglio fatto dove il contatto muove il vertice (prima della pelle) ferma i capi ma un vertice premuto dal contatto contro la pelle riceve dalla pelle una velocità pari a `g·dt` (telo sotto nella scena dei due teli: 6,5 mm/s; U: 5,6 mm/s): contatto muto e pelle sonora non si compensano. Contarli insieme a fine sotto-passo lo toglie (teli 0,47, U 0,04, libro 2,3 mm/s contro 6 di prima).

**Prima e dopo** (GPU, Apple M6, 600 passi; passo del riposo D81, velocità massima al passo 600, incroci a ogni secondo):

| Capo | prima | dopo |
| --- | --- | --- |
| abito-monospalla 38 | mai, 89 mm/s | 362, 3,5 mm/s |
| abito-monospalla 42 | mai, 43 mm/s | 380, 1,3 mm/s |
| tuta 54 | mai, 1246 mm/s, 74 incroci | mai, 296 mm/s, 73 incroci |
| abito 38 | 305 | 313 |
| abito 42 | 438 | 403, poi uno scivolamento ai passi 600–700 (76–81 mm/s) e fermo dal 900 |
| abito 44 | 362 | 360 |
| gonna-ruota 38 | 412, ferma fino al passo 1500 | 343, poi dal passo 600 si muove a 4–34 mm/s fino al 1500 |
| pantaloni 44 | 252 | 242 |
| tuta 44 | 248 | 248 |
| abito-lungo 44 | 465 | 417 |
| abito 44, nove trascinamenti | 5 fermi su 9; un giro con 10 incroci | 7 fermi su 9; un giro con 1 incrocio |

Zero incroci in tutti i capi tranne tuta 54, che incrocia già senza contatto (54 coppie al primo secondo, 50 a riposo): è annodata dalla posa e il contatto non la scioglie. I due trascinamenti che non si fermano: seme 2 (una coppia incrociata dal rilascio) e seme 5 (nessun incrocio).

**Nel prodotto, dieci capi × nove taglie** (`drape_golden the_rest_without`, 2026-12-23 00:31): **si fermano tutti e 90, con zero coppie incrociate.** Prima monospalla 38 e 42 arrivavano al limite. tuta 54 nel prodotto si ferma a 264: i 73 incroci della tabella sopra sono del test diretto, che accende il contatto subito, senza l'attesa di D159 per le pose già incrociate.

| Capo | Riposo con il contatto, taglie 38–54 |
| --- | --- |
| `gonna-piega` | 384 · 392 · 376 · 344 · 360 · 400 · 376 · 376 · 376 |
| `corpetto-piega` | 120 · 152 · 128 · 128 · 536 · 120 · 120 · 1000 · 120 |
| `gonna-ruota` | 336 · 352 · 408 · 408 · 408 · 424 · 344 · 416 · 336 |
| `corpetto-manica` | 192 · 200 · 208 · 208 · 224 · 192 · 216 · 216 · 232 |
| `abito` | 296 · 408 · 296 · 360 · 320 · 368 · 368 · 376 · 344 |
| `corpetto-manica-lunga` | 208 · 192 · 224 · 208 · 200 · 192 · 216 · 184 · 176 |
| `pantaloni` | 208 · 256 · 264 · 240 · 264 · 216 · 224 · 272 · 272 |
| `tuta` | 192 · 208 · 200 · 248 · 240 · 240 · 256 · 240 · 264 |
| `abito-lungo` | 400 · 408 · 392 · 424 · 424 · 456 · 464 · 456 · 448 |
| `abito-monospalla` | 320 · 528 · 376 · 312 · 336 · 360 · 400 · 376 · 344 |

**Costo.** La passata in sé non si misura: `sim.solve` abito 44 con liste fatte una volta 2,408 → 2,409 ms; con il rinnovo, nella stessa sessione, mediana 3,30 senza e 3,16–3,19 con (la macchina era più carica che alle 23:46, quando la mediana era 2,57).

**Problemi aperti.**
- **gonna-ruota 38 è peggiorata oltre il riposo**: raggiunge D81 prima (343 contro 412) ma poi si rimuove a 4–34 mm/s, mentre prima restava ferma. abito 42 ha uno scivolamento dopo il riposo e poi si ferma davvero. Se l'app smette di simulare al riposo non si vede, ma vuol dire che resta una fonte di energia o uno scorrimento lento che non ho trovato. Sospetto non verificato: il taglio è lungo `d`, che contiene anche l'attrito, e quando ripara in eccesso restituisce una frazione dell'attrito.
- tuta 54 e i semi 2 e 5: sopra.
- `the_garments_fall_without_crossing_and_rest` (ignorato) fallisce su tuta 54, com'era prima con monospalla 38 e 42.
- Non verificato: i test di `mou-core` che misurano il capo nel prodotto con soglie prese con il contatto di prima; il browser; tessuti diversi da Tela.

**Come si rifà.** `MOU_ONLY="gonna-ruota 38" cargo test -p mou-core --release --test gpu_touch_abito -- the_garments_fall --ignored --nocapture` (senza `MOU_ONLY` tutti e dieci); i trascinamenti come sopra, `MOU_ONLY="seed 2."` per un giro solo. Per tornare al contatto di prima: `inelastic: false` in `TouchTuning::GPU` e togliere la chiamata a `encode_settle` in `Solver::encode_grabbing`.

### La presa in `App`: che cosa resta aperto (2026-12-23)

- **m2 e m7 della revisione della presa** restano aperti, per decisione del coordinamento. m2: una scelta di hover in volo ritarda la pressione, perché ce n'è una alla volta: qualche frame in più prima che la presa parta. m7: ogni scelta alloca (`Arc::clone` e la chiusura di `map_async`) e nessun test conta i frame con una scelta di hover ciascuno.
- Un raggio che passa esattamente per un vertice può non trovare nessuno dei suoi triangoli e colpire quello che c'è dietro (visto una volta, gonna a ruota 44: 1 punto mancato in mezzo al tessuto, proprio sul vertice, su una griglia di 169). Con un puntatore vero è raro; la vista gira e basta ripremere.
- Abito 44 tirato in su dall'orlo di 100 px: 6 coppie incrociate dopo il rilascio in un giro, 0 in un altro con il punto preso 1,5 px più in su (misure fatte con le modifiche non committate al contatto già nell'albero).

## Il riposo dopo la presa — interrotto (2026-12-23, 11:30)

**Chiuso la sera dello stesso giorno: la sezione dopo questa. Quello che segue è lo stato a mezzogiorno.**

**Stato.** Il lavoro è tutto in `8e0d631` (wip); il commit subito dopo rimette il contatto di prima, quindi il prodotto non è cambiato. Per riprendere: `git revert` di quel secondo commit.

**Cause provate.** (1) Il taglio anelastico lungo `d` restituiva attrito, come si sospettava: ora si conta a parte, contatto per contatto, la sola riparazione lungo la normale (`touch::spare`). (2) La media diluisce un contatto profondo fra tanti leggeri e la presa fa passare i teli: peso con la profondità (`deep_weight`), massa divisa fra i contatti (`parts_of`, Tonge et al. 2012; rilassamento 1,2), presa che cede dove il telo è premuto (`grab::step_max`).

**Misure di `8e0d631`** (Apple M6, Metal). Trascinamenti 9 fermi su 9, zero incroci (prima 7 e 8). Orlo tirato in su, 24 tirate a capo: abito 44 24 ferme e 24 pulite (prima 23 e 24), gonna-ruota 38 24 e 24 (prima 14 e 21). gonna-ruota 38: riposo a 315, poi 3 passi isolati sopra 10 mm/s su 1500 (prima 460). Tempo di due passi, abito 44, tre alternanze, load 10–17: 95° da 9,9–10,0 a 7,2 ms (sfere ordinate per secchio, `TOUCH_MOVED_MM` da 2 a 4). `gpu/sim_abito_fall` dal runner headless: non misurato.

**Che cosa manca.**
- `app_grab what_happens_while_the_cloth_is_held` cade ("pulled", riga 373) con `8e0d631` e passa con il contatto di prima: causa non cercata.
- Cavallo (ricetta di `c337e2c`), 90 casi: pantaloni e tuta 48 40 coppie, 50 7, tuta 54 7, **uguali con il contatto vecchio e con il nuovo**: il nodo non viene da `8e0d631`. Con `8e0d631` però le due 48 non si fermano (1290) e tuta 54 si ferma a 592 invece di 320. Gli altri 85 casi: fermi, zero incroci. Sospetto non verificato: posa già incrociata e attesa di D159 troppo corta. Primo passo: contare gli incroci della posa e a ogni passo su pantaloni 48. Manca il controllo automatico su pantaloni 48, tuta 50 e 54.
- Non fatti: e2e in Chrome, wasm32, soglia di `app_cloth_no_alloc` da rimisurare (il test passa: 1 696 blocchi).

## Il cavallo e il riposo dopo la presa — chiusi (2026-12-23, sera)

**Esito. Nel prodotto i 90 casi (dieci capi × nove taglie, Tela) si fermano tutti con zero coppie incrociate; nove trascinamenti su nove fermi e senza incroci; `app_grab` verde; `gpu/sim_abito_fall` 7,5 ms al 95° (budget 8).** Il lavoro di `8e0d631` (massa divisa, riparazione a parte, presa che cede, sfere ordinate) è di nuovo acceso. Nessuna soglia di riposo, nessun budget e nessun test è stato allargato; nessun freno generale.

### Cavallo: quando nascono le coppie e chi le tiene

Contate a ogni passo, nel prodotto, con i pezzi e la posizione (`drape_golden the_pairs_that_cross_step_by_step`, ignorato: `MOU_ONLY="pantaloni 48"`, `MOU_DETAIL=1` per superfici e cuciture, `MOU_TOUCH=0` senza contatto).

- **Taglia 48 (pantaloni e tuta): 40 coppie, tutte al primo passo**, fra i due davanti (un pezzo e la sua copia specchiata) a x ≈ 0, y 650–700, z 44–65: gli interni coscia sotto il cavallo. Da lì in poi il contatto le tiene: 40 a ogni passo fino al riposo.
  - Nella posa la superficie di lavoro di ogni gamba (agio 10 mm) arriva a **1,5 mm dal piano di mezzo** per 40 mm sotto il cavallo (la pelle è a 9,5 mm: il posto c'è), e la sua normale punta all'altra gamba. Con l'offset di 2 mm (`place::OFFSET_MM`) ogni interno coscia parte **0,5 mm oltre il mezzo**, dentro l'altro. Alla 44 la superficie è a 1,7–3 mm e la posa resta dalla sua parte.
  - Il conto esatto non lo vedeva: le due metà sono immagini speculari al bit, quindi ogni triangolo incontra solo la propria immagine, spigolo su spigolo, e `cross.rs` conta uno spigolo che passa per l'*interno aperto* di un triangolo. `pose_crosses` era falso, nessuna attesa, contatto dal primo passo; il primo passo rompe la simmetria e le coppie diventano 40.
  - Quindi non era l'attesa di D159 (non scattava), né un lato deciso male in volo: il lato era sbagliato già nella posa. Gli interni coscia non sono sottili.
- **Taglie 50 e 54: 7 coppie, nate al secondo passo**, fra i due dietro, a x ≈ 0, y ≈ 705, z 0–18.
  - Qui la posa incrocia davvero, ma altrove: 12 coppie (50) e 6 (54) del davanti *con sé stesso*, nella piega dell'inguine sopra il cavallo (x ±6…15, y 730…744, z 67…101), più stretta dell'offset. `pose_crosses` è vero e il contatto aspetta tre passi.
  - L'attesa fa il suo lavoro (al primo passo le 12 sono 0), ma **in quei tre passi niente tiene separato il resto del capo**: le cuciture si chiudono a 1500 mm/s e i due dietro si attraversano sotto il cavallo. Al terzo passo il contatto si accende e li tiene incrociati. L'ipotesi dell'attesa era giusta a metà: non è corta, è l'attesa stessa che fa danno su un capo con due gambe.
- Con il contatto spento sono 0 perché senza contatto niente tiene incrociato ciò che la cucitura scioglie: la forma delle gambe (`legs.rs`) non c'entra, e non è stata toccata.

### Correzioni (`mou-sim/src/place.rs`, `mou-core/src/scene/drape.rs`; D170)

1. **Nessun vertice parte oltre il mezzo del corpo** (`write`, `MIDDLE_KEEP` = 0,5): se la normale porta il vertice verso il piano x = 0, l'offset si accorcia quanto serve a lasciarlo a metà della distanza che il suo punto di superficie ha dal piano. Ogni metà resta nel suo semispazio: le due non possono avere un punto in comune. Ogni altro vertice ha i byte di prima.
2. **Nessun pezzo parte attraverso sé stesso** (`part_piece`, `APART_ROUNDS` = 6): conto esatto delle coppie del pezzo; se ce ne sono, l'offset dei vertici di quei triangoli si dimezza, fino a sei volte, l'ultima a zero (sulla superficie di lavoro il pezzo non si incrocia). Resta la posa con meno coppie. Un pezzo pulito costa un conto e non cambia.
   - È un'unità di lavoro a sé nella scena (`Phase::Part`, fra il piazzamento di un pezzo e quello del successivo). Dentro il piazzamento il conto (0,2–2 ms a pezzo) portava la fetta peggiore dell'abito oltre i 6 ms; così resta 4,86 ms (tre giri, load ≈ 55).
   - Un vertice di cucitura trattenuto parte fino a 2 mm dal suo compagno: la cucitura lo chiude come ogni cucitura che parte aperta.
3. D159 resta per le pose incrociate *fra pezzi diversi* (`corpetto-manica` 48–54 all'ascella). Pantaloni e tuta ora partono puliti alle nove taglie e hanno il contatto dal primo passo.

Controllo automatico non ignorato: `drape_golden the_legs_do_not_cross_at_the_crotch` (pantaloni 48, tuta 50 e 54: posa con zero coppie, ogni pezzo nel suo semispazio, a riposo da soli, zero coppie; 5 s). In `mou-sim/tests/place.rs`: casi a mano (interno coscia a 1,5 mm, piega di 12°, vertici lontani o girati dall'altra parte: byte di prima) e proptest (una gamba e la sua immagine partono separate).

### `app_grab what_happens_while_the_cloth_is_held`

Non era il contatto. Il test preme sul pixel del vertice più avanti della gonna a riposo, cioè fa passare il raggio *esattamente* per un vertice; ogni triangolo decide da sé se il raggio è dentro, e a volte tutti quelli attorno al vertice lo trovano appena fuori: il raggio attraversa il telo, incontra la pelle e la pressione gira la vista. Era il difetto già annotato in "La presa in `App`" (1 punto su 169); con il contatto nuovo la gonna si ferma in un punto dove capita. Provato: a ±0,4 px dallo stesso pixel la risposta è «tessuto».

Correzione (`grab::PICK_EDGE` = 1e-3, in `ray_triangle` e in `pick.wgsl`): un raggio che passa un triangolo entro un millesimo oltre un suo lato lo incontra su quel lato (15 µm di tessuto in più attorno a un bordo), e il punto è riportato sul triangolo. Test: un raggio per ogni vertice e per un punto di ogni lato, da tre occhi (CPU, 14 400 raggi; GPU, un vertice su tre): nessuno manca il telo. Il test di `app_grab` non è stato toccato (solo il messaggio dell'asserzione dice quale gesto).

### Prima e dopo

Nel prodotto (`drape_golden the_rest_without`, 309 s), passo del riposo e coppie incrociate, taglie 38–54; prima = ricetta nuova con il contatto di prima (`*` = con `8e0d631`: 1290, mai fermo):

| Capo | Prima: riposo | Prima: coppie | Dopo: riposo | Dopo: coppie |
| --- | --- | --- | --- | --- |
| `pantaloni` | 272–368; 48 fermo a 368 (`*` 1290) | 0 · 0 · 0 · 0 · 0 · **40** · **7** · 0 · 0 | 288 · 296 · 344 · 352 · 368 · 304 · 320 · 312 · 368 | 0 a tutte |
| `tuta` | 320–400; 48 a 368 (`*` 1290); 54 a 320 (con `8e0d631` 592) | 0 · 0 · 0 · 0 · 0 · **40** · **7** · 0 · **7** | 360 · 376 · 368 · 392 · 384 · 360 · 328 · 376 · 344 | 0 a tutte |
| gli altri otto capi | fermi | 0 | fermi (120–1000: `corpetto-piega` 46 e 52 come sempre) | 0 a tutte |

Riposo degli altri capi, dopo: `gonna-piega` 384 · 392 · 376 · 344 · 360 · 400 · 376 · 376 · 376; `corpetto-piega` 120 · 152 · 128 · 128 · 536 · 120 · 120 · 1000 · 120; `gonna-ruota` 312 · 368 · 360 · 448 · 424 · 432 · 304 · 408 · 336; `corpetto-manica` 192 · 184 · 248 · 208 · 208 · 192 · 232 · 256 · 224; `abito` 296 · 368 · 296 · 360 · 312 · 328 · 400 · 392 · 424; `corpetto-manica-lunga` 208 · 192 · 224 · 208 · 200 · 192 · 192 · 184 · 176; `abito-lungo` 416 · 384 · 440 · 432 · 424 · 488 · 512 · 720 · 456; `abito-monospalla` 344 · 352 · 360 · 328 · 296 · 304 · 344 · 368 · 336.

| | Prima (contatto di prima) | Dopo |
| --- | --- | --- |
| Trascinamenti dell'abito 44, nove giri (`gpu_touch_abito the_dress_dragged`) | 7 fermi su 9, un giro con 1 incrocio | **9 su 9** (285–431 passi dal rilascio), 0 incroci |
| Dieci capi con il contatto dal primo passo (`the_garments_fall_without_crossing_and_rest`) | cade su tuta 54 (mai ferma, 73 incroci) | passa: zero incroci a ogni secondo, tutti fermi (298–431) |
| `app_grab` | verde (con `8e0d631`: `what_happens_while_the_cloth_is_held` rosso) | verde, 9 su 9 |
| Fetta peggiore della costruzione dell'abito 44 (`drape_scene`) | 4,87 ms | 4,86 ms |
| Orlo tirato in su da ogni lato, 24 prese per capo (`the_hem_pulled_up_from_every_side`) | non rilanciato sul contatto di prima | abito 44 e `gonna-ruota` 38: **24 su 24** fermi, 24 senza incroci |

### Tempi

`gpu/sim_abito_fall`, dal banco vero (`headless --until-still`, il binario di `56ec45c` e quello di adesso, alternati cinque volte; Apple M6, Metal, **macchina carica: load 42–58** per altri test in corso):

| | mediana `sim.solve` a frame | 95° | massimo (primo frame) | riposo simulato |
| --- | --- | --- | --- | --- |
| prima | 5,96 · 5,98 · 6,69 · 6,01 · 6,84 ms | **10,24–10,29 ms** | 18,8–19,2 | 4,25–4,55 s |
| dopo | 6,03 · 6,11 · 6,08 · 6,33 · 6,09 ms | **7,49–7,61 ms** (budget 8) | 16,6–17,4 | 4,25–4,62 s |

Il margine sul budget è 5–6%, misurato a macchina carica: da rifare a macchina ferma con `node scripts/check.mjs --only=bench`. `real/drape_rest_abito_44` (budget 5 s) resta dentro.

**Il costo della posa.** Il conto delle coppie di un pezzo (`part_piece`) costa, sull'abito 44, 1,08 ms in tutto (0,08–0,61 a pezzo; tempo minimo di sessanta giri, macchina carica), sui 3,76 della posa; `abito-lungo` 54: 1,87 su 10,6; tuta 54: 1,32, con un pezzo corretto (3 coppie, 8 vertici trattenuti). `sim/place_abito` (budget 20 ms) ora lo misura dentro, come prevedeva il piano per AC-D18 (§13.6, punto 8). **Le mediane di criterion non sono misurabili stanotte** (la stessa posa dà da 5 a 50 ms secondo il carico). A macchina ferma `sim/place_abito` e `scene/drape_build_abito` risulteranno circa 1 ms sopra la baseline del 2026-12-10 (3,57 e 5,07 ms), cioè oltre il 10% della regola: la baseline va riscritta allora, con questo motivo, in un commit suo (`benches/baselines/README.md`). I budget assoluti (20 e 150 ms) sono lontani.

### Che cosa resta

- **Il conto esatto non vede un incrocio speculare al bit.** `pose_crosses` può dire falso di una posa incrociata fra una metà e la sua immagine. La regola del mezzo toglie il caso alla radice nella posa; il contatore (`cross.rs`) non è stato cambiato.
- **L'attesa di D159 resta pericolosa** per un capo con la posa incrociata fra pezzi diversi *e* due parti che si chiudono l'una sull'altra: nei tre passi senza contatto tutto può attraversarsi. Oggi scatta solo su `corpetto-manica` 48–54, dove regge (controllato: `a_sleeve_posed_across_itself_comes_apart`). La cura vera resta AC-D18 fra pezzi diversi.
- **Dopo il riposo qualcosa si muove ancora** in `gonna-ruota` 38 (fino a 42 mm/s negli ultimi due secondi di dieci) e `abito-lungo` 44 (68 mm/s): il prodotto smette di simulare al riposo e non si vede, ma la fonte non è trovata.
- `abito-lungo` 52 si ferma a 720 passi (gli altri 384–512): lento, non al limite.
- Non provato: tessuti diversi da Tela su pantaloni e tuta; tempi a macchina ferma (caduta e baseline dei due banchi della posa); un telefono vero.

**Come si rifà.** I 90: `cargo test -p mou-core --release --test drape_golden -- --ignored --nocapture the_rest_without`. Il cavallo passo per passo: `MOU_ONLY="tuta 50" MOU_DETAIL=1 … -- --ignored --nocapture the_pairs_that_cross`. I trascinamenti: `… --test gpu_touch_abito -- --include-ignored --nocapture the_dress_dragged`. Per tornare al contatto di prima: `git revert` del commit "split mass, spare repair, yielding grab and sorted balls back on". La posa di prima: togliere `Phase::Part` dalla scena e la regola del mezzo da `place::write`.

## Il tremolio dopo l'orlo tirato in su — chiuso (2026-12-24, D184)

**Sintomo.** Abito 44, orlo tirato in su e lasciato: 1–3 vertici sulla cucitura del fianco sinistro a 10–25 mm/s per 18–26 s (2 prese su 72).

**Causa.** Una piega del dietro sta infilata sotto la cucitura, a uno spessore esatto. Due coppie di spigoli (v2458–v3209 e v2458–v3231 con v5169–v5194, altezza 2,000 ± 0,02 mm) cominciano e smettono di spingere, un ciclo di 13 sotto-passi. A ogni scambio il vertice passa da un contatto (risolto esatto) a due (rilassati di 1,2, `TOUCH_SPLIT_RELAX`): il contatto che non se n'è mai andato chiude un quinto in più o in meno, e questo sposta l'altro di nuovo attraverso lo spessore.

**Prove** (oracolo CPU dagli stati della GPU 600 passi dopo il rilascio, due prese; riposo = 30 passi sotto 10 mm/s):

| Leva | Esito |
| --- | --- |
| com'era | mai fermo |
| rilassamento 1,0 invece di 1,2 | fermo a 30 passi |
| carico del passo stesso, senza ritardo | mai fermo: non è il ritardo |
| peso che nasce graduale sopra lo spessore (0,02–0,2 mm) | mai fermo, peggio |
| memoria del carico 0,5 | mai fermo: più corta del ciclo |
| memoria 0,9 · 0,95 · 0,98 | fermo a 30–31 passi |
| 0,95 con tetto 1,2 · 1,5 | trema ancora (una delle quattro prove si ferma, a 95 passi) |
| 0,95 con tetto 2 · 4 | fermo a 30 passi |
| senza divisione della massa, senza coppie di spigoli, o con la coppia cucita come punto solo (`welded`) | fermo |

Esclusi (trema lo stesso): età delle liste (1, 10, 30), `deep`, `inelastic`, attrito fra i teli, adesione, virgola fissa, 60 sotto-passi, la pelle (correzione zero). Togliere i cardini attraverso la cucitura (D175) o dimezzarne la rigidezza ferma il tremolio, ma perché cambia la posa: il cardine non è la causa. La coppia cucita c'entra come luogo (il contatto spinge un gemello solo e la apre di 32 µm), non serve toccarla.

**Correzione.** Il carico di un vertice (`parts_of`) sale subito e scende di un ventesimo a sotto-passo (`TOUCH_LOAD_KEEP` 0,95), ricordando al più due contatti (`TOUCH_LOAD_KEPT_MOST`). Due righe in `touch.rs` e in `apply_touch.wgsl`, nessun buffer né passata in più. Non è un freno: non tocca le velocità, e chi non perde contatti non cambia.

**Il tetto serve.** Senza, un contatto profondo (peso 16) resta nella memoria per decine di sotto-passi e i contatti seguenti chiudono un sedicesimo: `abito-monospalla` 52 non si fermava più (1.290 passi, una piega sotto il braccio con due spigoli passati l'uno nell'altro, 1.145 mm/s), con 0,9, 0,95 e 0,98 allo stesso modo. Con il tetto si ferma a 352.

**Numeri, prima → dopo.** Prese dell'orlo da 36 lati: abito 70 ferme e 71 pulite → 72 e 72; `gonna-ruota` 38 72 e 72 → 72 e 72. 90 casi: 90 fermi, zero coppie (il più lento `abito-lungo` 50, 472). Nove trascinamenti su nove. Caduta dell'abito, 95° di `sim.solve`: 6,82–6,93 → 6,80–6,82 ms.

**Un test spostato.** `the_fixed_sum_is_the_float_sum_to_its_grain` guardava il libro al passo 60, dove la passata sposta ormai 0,8 µm (prima 1,0, con la guardia a 1,0): ora guarda il passo 50 (5 µm), soglie uguali. Visto facendolo: al passo 30 le due somme distano 4,3–4,5 grani, oltre i 4 che il test ammette, prima e dopo allo stesso modo; non cercato.

**Resta.** Da quello stato incrociato di `abito-monospalla` 52 il contatto non esce da solo, né con la correzione né senza: due spigoli dello stesso pezzo già passati oltre restano a combattere. Il conto delle coppie lì diceva zero.

## I nodi dopo i trascinamenti (2026-12-28)

**Domanda.** `the_dress_dragged_about_eight_times` con il campo della pelle del prodotto (D203) finiva il seme 5 con 4 coppie incrociate; con la pelle viva otto semi puliti su otto. Caso o D203?

**Misura** (`gpu_touch_abito how_often_the_drags_leave_a_knot`, ignorato; abito 44, GPU; un giro = caduta, sei trascinamenti in 600 passi, riposo). Giri che finiscono con coppie incrociate, e coppie in tutto:

| Semi | Tessuto | vive, una parete | vive, due pareti | smussate, una parete | smussate, due pareti (prodotto) |
| --- | --- | --- | --- | --- | --- |
| 1–128 | Tela | 0 / 128 · 0 | 1 / 128 · 7 | 3 / 128 · 11 | 3 / 128 · 19 |
| 1–128 | Seta | 1 / 128 · 5 | 0 / 128 · 0 | 1 / 128 · 4 | 2 / 128 · 8 |
| 129–512 | Tela | — | 4 / 384 · 18 | — | 2 / 384 · 8 |
| 129–512 | Seta | — | 1 / 384 · 1 | — | 1 / 384 · 4 |

- **La spinta da due pareti non c'entra**: 5 su 512 senza, 6 su 512 con.
- **Le punte smussate**: sui primi 128 semi 2 contro 9 su 512 (p ≈ 0,065), troppo per tacere e troppo poco per dirlo. Per questo il secondo giro, su semi nuovi e con la misura fissata prima: 5 contro 3 su 768. In tutto 7 contro 12 su 1.280 (p = 0,36, Fisher). Nessuna differenza misurabile; con così pochi eventi un rapporto fino a circa due non si può escludere.
- "Una parete" è la crescita ferma un'unità in ultima cifra sotto 1: la spinta doppia aspetta l'1 e non si accende mai.

**Dove e quando.** 19 giri annodati su 2.560. Sempre un pannello su sé stesso, mai due pezzi diversi: 15 volte all'orlo o poco sopra (a 597–703 mm dal seno o dall'ascella), 4 più in alto sul davanti; il più vicino al seno o all'ascella è a 236 mm. In 15 giri le coppie ci sono già all'ultimo rilascio, in 4 nascono nei primi 30 passi dopo. Una volta fatte restano (AC-D2: il contatto non scioglie).

**Limite noto.** Un trascinamento violento annoda l'abito circa una volta su cento in Tela (13 su 1.280) e una su duecento in Seta (6 su 1.280); il prodotto non lo scioglie finché il capo non si rimette. In Tela 8 dei 13 giri annodati non si fermano in 720 passi, mentre tutti i 1.267 puliti si fermano; in Seta uno pulito su 1.274 no (seme 15, vive, due pareti). In nessuno dei 2.560 un lato oltre 1,38 volte la carta, una cucitura oltre 0,33 mm o un vertice nella pelle. Come la piega passi da parte a parte mentre è tenuta non l'ho cercato.

**Il test.** Otto semi puliti non dicono nulla: a 1 su 100 cadono 8 volte su 100 a ogni cambio dell'ultima cifra di un numero, e a 1 su 10 passano 4 volte su 10. Ora `the_dress_dragged_about_many_times` ne fa 64 (circa cinque minuti) e chiede: ogni giro pulito si ferma; al più 3 annodati (a 1 su 100 cade 4 volte su mille, a 1 su 20 4 volte su 10, a 1 su 10 9 su 10); nessuna coppia entro 200 mm da seno e ascella, dove agisce D203; e a ogni giro, come prima, lati, cuciture e pelle.

**Come si rifà.** `MOU_FROM=1 MOU_RUNS=128 MOU_FABRIC=seta MOU_VARIANT="both walls" cargo test -p mou-core --release --test gpu_touch_abito -- how_often --ignored --nocapture`.

## I nodi dopo i trascinamenti: la causa (2026-12-28, sera)

**Causa principale.** Le liste del contatto si guardavano ogni 10 sotto-passi. Una coppia che non è in lista era a più di 12 mm (la portata) quando le liste sono state fatte, e tocca a 2 mm: ha 10 mm da percorrere, cioè la lista regge fino a 1 mm a sotto-passo (1,8 m/s, il limite già scritto in `cpu_touch`). In una caduta basta. La gonna strattonata, o lasciata di colpo, frusta: i due lembi si avvicinano di 1,2–1,9 mm a sotto-passo (2,2–3,4 m/s). Vanno da "fuori portata" a "dall'altra parte" fra due sguardi, e nessun contatto li vede mai. Poi la lista li trova già incrociati e li tiene così (AC-D2).

**Prove** (`gpu_touch_abito how_a_knot_is_tied`; i giri sono ripetibili al bit):

- *Il sotto-passo.* Tela, seme 5, passo 79, vertice 2423 contro il triangolo 4925: all'ultimo sguardo dista 12,6 mm (la portata è 12), poi 11,2 · 9,8 · 8,4 · 7,0 · 5,6 · 4,2 · 2,9 · 1,6 · 0,4 · −0,8. La sua riga è vuota per tutto il tempo.
- *Lo stesso giro, cambiando solo il passo del nodo.* Le liste guardate ogni 5, 3 o 1 sotto-passi in quel solo passo. Degli 11 nodi "in nessuna lista" (sotto), **8 non nascono e il giro resta pulito fino alla fine in tutte e tre le prove**: Tela 5, 17, 67, 73, 105, 261, 481; Seta 105. Come controllo, tutte le posizioni spostate a caso di 1 o 10 µm prima di quel passo: il nodo viene lo stesso, 11 su 11. Quindi non è il caso a scioglierlo. Seta 452 e 82: quel passo è pulito, ma tornando a 10 un'altra coppia passa al passo dopo in tre prove su sei. Tela 452: nessun effetto, perché la coppia si era già avvicinata fuori lista nel passo prima; non rifatto su quel passo.
- *Quanti.* I 19 giri annodati della tabella qui sopra sono 17 nodi diversi. In **11** la coppia non era in nessuna lista: Tela 5, 17, 67, 73, 105, 261, 452, 481; Seta 105, 452 e 82. Nell'ultimo la riga dello spigolo era piena (16 su 16) e la coppia, a 6,8 mm, era rimasta fuori: ma è lo stesso difetto, a uno sguardo più vicino entra.
- *I contatti che nessuna lista ha* (`how_many_contacts_no_list_has`, semi 601–603, alla fine di ogni passo, contro l'oracolo): 5 su 16.615 con uno sguardo ogni 10 sotto-passi, 0 con 3, 2 o 1.

**Correzione.** Da quando il tessuto è preso, e finché il contatto non si riaccende (capo rimesso o altro tessuto), le liste si guardano ogni 2 sotto-passi (`TOUCH_REFRESH_HELD`, `Contact::touching`). Anche dopo il rilascio: molti nodi nascono nel ritorno. Si rifanno solo se qualcosa si è mosso di 4 mm, come prima. La caduta non cambia di un byte e il suo budget non è toccato.

**Costo, contato e non cronometrato** (`how_often_the_lists_are_made`, semi 5, 17, 601, 600 passi l'uno). Per passo: sguardi da 3 a 15; liste rifatte in media da 1,50 a 1,93, al 95° da 3 a 4, al massimo da 3 a 10. Con i tempi misurati per AC-T08 (circa 0,05 ms uno sguardo, 0,77 un rinnovo) fa circa 0,9 ms a passo in più, solo dopo una presa. È una stima: il frame mentre si tira va misurato a macchina ferma.

| Ogni quanti sotto-passi | Sguardi a passo | Liste rifatte: media · 95° · massimo |
| --- | --- | --- |
| 10 (caduta) | 3 | 1,50 · 3 · 3 |
| 5 | 6 | 1,73 · 3 · 6 |
| 3 | 10 | 1,85 · 4 · 10 |
| **2 (dopo una presa)** | 15 | 1,93 · 4 · 10 |
| 1 | 30 | 2,03 · 5 · 12 |

**Prima e dopo: la frequenza non dice niente.** Tela, semi nuovi 513–896, 384 giri per parte. Il numero è stato fissato prima di guardare gli esiti (la Seta, prevista, è stata tolta per il tempo, sempre prima di guardarli).

| | Prima (ogni 10) | Dopo (ogni 2) | Fisher |
| --- | --- | --- | --- |
| Giri che finiscono annodati | **0** / 384 | **1** / 384 | p = 1 |
| Giri con un incrocio a qualche conteggio, anche se poi si scioglie | 10 / 384 | 9 / 384 | p = 1 |

Prima della correzione, sugli stessi 384 semi, non si è annodato niente: con eventi così rari la prova non poteva mostrare un calo, e **non lo mostra**. Il nodo rimasto dopo (seme 773) è del secondo tipo, qui sotto: coppia in lista, piega schiacciata. Perciò `the_dress_dragged_about_many_times` non è stato stretto. Quello che è provato è il meccanismo, nodo per nodo, non un calo della frequenza.

**I semi noti, con la correzione.** Puliti: Tela 5 e 17, Seta 82 e 452 (liste); puliti anche Tela 412 e Seta 73, che sono pieghe schiacciate: lì il giro è diventato un altro, può essere caso. Ancora annodati: Tela 121 e 217, come ci si aspetta. Orlo tirato in su da ogni lato, abito 44 e `gonna-ruota` 38: 24 su 24 fermi e senza incroci, tutti e due.

**Un controllo cade, ed è da decidere.** `app_cloth_no_alloc` conta i blocchi di memoria di un frame mentre si tira. Uno sguardo sono 12 dispatch, quasi sempre a vuoto, e wgpu alloca circa un blocco per dispatch registrato: 24 sguardi in più a frame portano da 1.885 a **2.222** blocchi (soglia 1.923) e con `debug_assertions` da 11.585 a **15.260** (soglia 11.817). Il codice nostro non alloca niente. La soglia non è stata toccata. Con uno sguardo ogni 5 sotto-passi si passerebbe lo stesso, di circa il 6%: qualunque sguardo in più la supera. La caduta resta nella sua soglia (1.820).

**Che cosa resta: le pieghe schiacciate.** Negli altri 5 nodi le liste non c'entrano. Sono pieghe strette vicino alla mano: vertici con decine di contatti (carichi da 30 a 350) che a ogni sotto-passo saltano avanti e indietro di 0,5–1,4 mm, finché uno passa.

- Tela 412 e Seta 73: la coppia di spigoli è in lista e dalla parte giusta, e passa lo stesso. In Tela 121 anche, insieme a un vertice contro un triangolo escluso perché vicino sul capo cucito.
- Seta 15: passa un vertice contro un triangolo escluso allo stesso modo.
- Tela 217: due spigoli quasi paralleli a 0,2 mm (seno sotto `EDGE_ACROSS`): lì non c'è contatto fra spigoli e il lato segue la coppia, quindi il lato giusto si perde.

Perché saltino **non è provato**. Una prova sul processore, dallo stato del seme 412 e senza la mano (non tenuta nel codice), trema ancora togliendo la divisione della massa, il peso della profondità o gli spigoli: nessuna delle tre, da sola, è la causa. Seta 404 (una coppia che va e viene) non è classificato.

**Come si rifà.** I nodi di prima: `MOU_LOOKS=10 MOU_SEEDS=5,17 cargo test -p mou-core --release --test gpu_touch_abito -- how_a_knot --ignored --nocapture`; con `MOU_CLOSE=1` stampa i sotto-passi. Gli altri semi vogliono `MOU_FABRIC` e `MOU_VARIANT` della tabella sopra.

## The knots after the drags: a cure at the cause (2026-12-29)

*(In English from here on, as the rest of the project now is.)*

**Taken back.** The look at the lists every 2 substeps once the cloth is taken (`TOUCH_REFRESH_HELD`, the section above) is reverted. It recorded 144 dispatches more in every step, took `app_cloth_no_alloc` over its limit (2,222 blocks against 1,923) and on 384 fresh seeds showed no drop (0 knotted before, 1 after). The 19 known knotted runs still knot, all of them, on the tree after the revert.

**The inequality.** A pair in no row was more than `R` = 12 mm apart (the reach) when the lists were made, and touches at `h` = 2 mm (the thickness). The lists are looked at every `T` = 10 substeps and made again if some vertex has moved more than `m` = 4 mm. If the lists are made at every look, as they are while cloth moves fast, a pair is seen in time when the two vertices close by less than `R − h` in `T` substeps: `2·s·T ≤ R − h`, with `s` the pace of a vertex, mm a substep. So the lists hold `s ≤ (R − h) / 2T` = **0.5 mm a substep each, 0.9 m/s**. There are four symbols and so four levers: the pace `s`, the reach `R`, the looks `T`, the gate `m`.

**How fast the cloth goes** (`how_fast_the_cloth_goes`, as the steps were, seeds 5 and 17, a substep at a time). The fastest vertex while the cloth is held: median 0.17 and 0.65 mm a substep, 95th percentile 1.07 and 1.02, most 1.80 and 1.55; with the cloth let go, most 2.00 and 2.16. Over 1 mm in 6% of the substeps held; in seed 5 nine times in ten that vertex is within 60 mm of the hand (a fold pressed under it that shakes), in seed 17 four in ten. The vertices the hand holds: 95th percentile 0.34 and 0.72, most 1.05 and 1.55. The target of the hand itself goes 0.22 mm a substep (400 mm/s). The hand is a force, not a speed: it pushes each held vertex by up to 0.25 mm in every substep (`GRAB_STEP_MAX_MM`) on top of the speed the vertex already has, so cloth that was held back and comes free is flung.

**When the 19 known knotted runs are tied** (the leg of the mouse and the count at which pairs first cross, printed by `how_often_the_drags_leave_a_knot` as `SPAN`): 6 in the last ten steps of a drag, 6 in the twenty steps after a release, 6 in the first ten steps of the next grab, when the cloth of the last drag still flies, 1 elsewhere. In 15 of the 19 the cloth had been taken in the lower two fifths of the dress.

**Five cures compared on paper.**

| Cure | Lever | What it costs | What the user feels | What can go wrong |
| --- | --- | --- | --- | --- |
| A. The hand limited: no push on a held vertex that already goes its way at a pace | `s`, of the 64 held vertices | nothing: a dot product in `grab.wgsl` | nothing in the open (the target goes 0.22); the hand no longer slings cloth that comes free | it holds only what the hand pushes: the cloth that springs back when let go (2.0–2.2 mm a substep) and the folds that shake beside the hand are not held. 12 of the 19 runs timed above are tied after a release |
| B. A margin of the lists that grows with the speed measured | `R` | a reach of 2 + 2·10·2.2 = 46 mm: fifteen times the candidates, rows of 16 that fill (a full row loses contacts: Seta 82), a rebuild many times dearer exactly when the cloth moves most, the speed to measure (a pass more), and `near_main` is already at its 8 storage buffers | nothing in the motion; slower frames while pulling | the cure makes the defect (full rows); the cost has no bound. The cheap cousin, a gate `m` that shrinks with the speed, does not lift the 1 mm of `T` = 10 |
| C. The look inside a pass that exists, the rebuild by indirect dispatch at every substep | `T` | the look is free, but the rebuild is 11 dispatches that have to be recorded in every substep to be there when wanted: about 300 recorded dispatches a step, and wgpu allocates a block for each | nothing | `app_cloth_no_alloc` falls as yesterday (about 2,180 blocks); and with a look a substep the lists were made up to 12 times a step (table above), 9 ms |
| D. A cap on the speed along the normal of the pairs in the lists | `s`, of listed pairs | nothing | nothing | the proven cause is a pair in *no* list: it is never seen. The contact already takes the approach away (`settle`) |
| **E. A cap on the pace of every vertex once the cloth has been taken** | `s`, of all | nothing: a length and a compare a vertex in the velocity pass, a second entry point of `velocity.wgsl`; no dispatch, no buffer; a fall runs the pass it ran | the hand is followed as before (0.22 under 0.5). Cloth let go comes back at 0.9 m/s at most: a 300 mm drop takes 0.36 s instead of 0.25, and a recoil no longer whips | not a proof: with the gate at 4 mm two vertices may still close 2·(4 + 5) = 18 mm between two makings of the lists. A cut a vertex at a time does not keep the angular momentum of cloth that turns fast. The state stays until the garment is put on again |

Yesterday's cure (lever `T`, 2 substeps) costs 144 dispatches a step and is the one taken back.

**Chosen on paper: E.** It is the only one that holds every vertex to the pace the lists were built for, whoever moves it (the hand, the recoil, a fold that shakes), and it costs nothing. A is contained in it for the vertices held. The pace is not a new number: `TOUCH_TAKEN_PACE_MM = (TOUCH_REACH_MM − TOUCH_THICKNESS_MM) / (2 · TOUCH_REFRESH_GPU)`.

**What it is** (`touch::velocity_taken`, `velocity_taken_main`; D-number to be given). From the first step with the cloth held, until the contact is turned on again (garment put on again), the last pass of a substep reads the velocity from a displacement no longer than 0.5 mm. The position keeps every correction; only what is carried to the next substep is cut.

### The measure, fixed before the run

Written and committed before any run on the seeds below.

- **A harder series does not reach 10% of knots, and I say so now.** Ten harder ways of dragging were tried as the steps were, on pilot seeds 1001 on (in the notation of `MOU_SERIES`: steps, held, free, between jumps, far least and most, heights, to and fro): shake `576,60,12,6,200,300,0,0.5,0` 0 knotted of 24; snatch `600,30,10,30,250,300,0,0.5,0` 0 of 24; long `720,160,20,40,300,300,0,1,0` 0 of 16; to and fro `720,160,20,60,300,300,0,1,1` 0 of 16; hem `720,160,20,40,300,300,0,0.4,0` 0 of 18; pull `600,60,20,60,300,300,0,1,0` 0 of 8; the same re-taken after 6 steps 0 of 8; mild re-taken after 6 steps 0 of 8; mild 0 of 8; mild on `abito-lungo` 44 0 of 8 and on `gonna-ruota` 38 0 of 8. **0 knotted runs of 146.** A knot that stays comes about once in 800 drags (19 in 2,560 runs of six); 10% a run of six is one drag in 57, fourteen times as often, and none of these does that: with 0 of 146 their rate together is 2% a run at most (95%). At the rate measured, nine knots in the base, the least for a paired test to see even a perfect cure, are 7,300 drags an arm: two and a half hours of this GPU for the two arms with nothing else running.
- **What does have power: pairs that cross at some count.** A count of the pairs that cross every 10 steps, from the first drag to the rest. In the hem series it found some in 5 base runs of 16 (in 10 of 384 with the mild one). They are the same event, cloth through cloth; at the hem most slide out again over the free edge within 10 to 50 steps, which is why they do not stay.
- **Series**: `hem` (`HEM` in the harness). **Seeds**: 2001–2096, 96 runs an arm, Tela, the skin of the product ("blunt, both walls"), `abito` 44.
- **Arms**: the steps as they were (`MOU_FREE=1`) and the cure, on the same seeds.
- **Outcomes**: K, runs that end with pairs that cross (what was asked; expected to say nothing). X, runs with pairs that cross at some count. Guards: runs that never rest; how far a vertex is carried (the cloth still follows); the longest side.
- **Test**: exact McNemar on the seeds where the two arms differ, two-sided.
- **Rule**: the cure is proposed for merge if X drops with p < 0.05, K does not rise, and no guard is worse. If X shows no gain the answer is no, and the cure stays on the branch.
- **Second, with less power, on seeds 2001–2048**: yesterday's look every 2 substeps (`MOU_FREE=1 MOU_LOOKS=2`) and cure A, the hand limited at 0.3 mm a substep (from the pilot build; its code is not kept), each against the base.
- Pilot, not counted: on seeds 1001–1016 X was 5 of 16 as the steps were and 2 of 16 with the cure (3 seeds differ, all one way: p = 0.25).

### What came of it: no gain, and where the crossings of a hard drag are

**The fixed measure** (`hem`, seeds 2001–2096, Tela, the skin of the product; the cure is E at 0.5 mm a substep):

| | As the steps were | With the cure | Seeds that differ | Exact McNemar |
| --- | --- | --- | --- | --- |
| K: runs that end with pairs that cross | 1 / 96 | 1 / 96 | 1 : 1 | p = 1 |
| **X: runs with pairs that cross at some count** | **13 / 96** | **11 / 96** | 10 : 8 | **p = 0.81** |
| Runs that never rest | 1 | 1 | 1 : 1 | p = 1 |
| The fastest vertex in a run: median, most | 2,479 · 5,035 mm/s | 900 · 900 | | |
| Steps of the 720 with a vertex over 900 mm/s, median | 165 | 0 | | |
| The farthest a vertex is carried, median | 329 mm | 330 mm | | |
| The longest side over the paper, most | 1.306 | 1.294 | | |
| Steps to rest, median | 379 | 363 | | |

The cure did what it was built to do, no vertex ever over 0.9 m/s, and cloth went through cloth as often. **By the rule the cure is not proposed**, and the sim is back to what it was (below).

What the measure could see: with 96 seeds, X falling from 13 to 4 or fewer. It cannot tell a halving from nothing: the difference is 2 points of 13.5, between 7 worse and 11 better (95%). The pilot had put the base at 5 of 16; it is 13 of 96.

**Second arms, seeds 2001–2048** (base: K 1 of 48, X 6 of 48): the look every 2 substeps K 0, X 6 (3 : 3); the hand limited at 0.3 mm a substep (A) K 1, X 6 (5 : 5). Neither moves it.

**Looked at after the run, not fixed before: the crossings of a hard drag are under the hand.** All 13 base runs with a crossing, and all 11 with the cure, have it begin while the cloth is held. In the 13 of the base the triangles that cross are **2 to 5 mm from a vertex the hand holds** (the hand takes the cloth within 30 mm of the point): the patch held, or the fold under it, goes through a layer. 11 of their 16 stretches are seen at one count only, 4 last 10 or 20 steps more, one stays to the end (seed 2041, the knotted run). The 19 known knotted runs of the mild series are another thing: 6 begin with the cloth let go; of the 13 that begin with it held, 3 are within 5 mm of the hand (Tela 121 and 217, Seta 15: three of yesterday's five "pressed folds") and 10 are 49 to 526 mm from it.

So there are two events, and the measure with power counts the wrong one for this cure:

- **Under the hand**: in 13 hard runs of 96, mostly undone within 20 steps, one in 13 stays. No cure at the lists reaches it: on pilot seeds 1001–1003 not one contact of 144,146 was missing from the lists in a hard run as the steps were. The hand already gives where the contact repaired without stopping an approach (`grab::step_max`); it is not enough.
- **Away from the hand, cloth that whips**: the knots of the mild series, once in 800 drags. This is what E and yesterday's look are for, and neither is shown to work: K has no power here (1 against 1 of 96; yesterday 0 against 1 of 384).

**The known seeds prove nothing, for any cure.** The 19 known knotted runs again, mild series:

| Arm | End knotted, of 19 | Never rest |
| --- | --- | --- |
| As the steps were | 19 | 11 |
| The same, every coordinate moved by up to 1 µm before the first drag (`MOU_JITTER=1`) | 8 | 5 |
| The same, moved by up to 0.3 mm (`MOU_JITTER=300`) | **3** | 2 |
| E, the pace capped | 1 | 1 |
| A, the hand limited | 1 | 1 |
| The look every 2 substeps | 3 | 2 |

A run chosen because it knotted comes clean 16 times in 19 for being nudged by a third of a millimetre, with no cure at all. "The known seeds, with the correction" of yesterday's section was this, and so is today's 1 of 19.

**The cause, where it could be counted** (`how_many_contacts_no_list_has`, seeds 601–603, mild): contacts in no row 5 of 16,615 as the steps were (as yesterday), 1 of 30,251 with the cure, and that one with its row full. Three seeds: a hint, not a measure.

**What the cure left alone** (measured at `99b06b44`, where it is): the falls of the ten garments, positions and velocities after 300 steps, the same hash before and after; the lag behind the hand (`how_the_cloth_follows_the_hand`, 24 pulls by the hem) median 1.06 mm before and 0.98 after pulling out and up (95th percentile 46.7 both), 10.45 and 10.57 to and fro (43.5 both); `app_grab` 9 of 9, `app_touch` 2 of 2; `app_cloth_no_alloc` 1,885 blocks a frame held (limit 1,923), 1,820 falling with the contact; the GPU within 1.2e-4 mm of the oracle on the five scenes with the cap on. Not timed: `gpu/sim_abito_fall` (the machine ran at load 15 to 130; no dispatch was added).

**Where the branch is.** `crates/mou-sim` is byte for byte what it was before yesterday's look every 2 substeps: both cures are reverted (`028c6695`, `c56c4a43`). What stays is in the harness (`gpu_touch_abito`): the series (`MOU_SERIES`: `mild`, `hem`, or nine numbers), `SPAN` lines (when pairs cross, which leg of the mouse, how far from the hand), `MOU_MISSED` (contacts in no row, a run at a time), `MOU_JITTER` (the control), `MOU_GARMENT`, and the probes `how_fast_the_cloth_goes`, `how_the_cloth_follows_the_hand`, `what_the_falls_come_to`. The cure and the harness arm that measures it (`MOU_FREE=1` is the base) are at `99b06b44`; the hand limited (A) was a pilot and is not in any commit.

**What is left.**

- **The hand.** It is where a hard drag crosses the cloth, and the measure for a cure exists: `hem`, 96 seeds, X is 13 as the steps are; a cure has to bring it to 4 or fewer to be seen. Not looked at: whether the pair is in a list when it goes through, and what `step_max` says in those substeps.
- **The knots away from the hand.** A measure with power is about 1,200 mild runs an arm (9 knots expected in the base), two and a half hours of this GPU with nothing else running. E is ready for it at `99b06b44`.
- With E, the gate of 4 mm still lets a pair close 18 mm between two makings of the lists; not seen in the counts above, not excluded.

**How to redo.** The fixed measure, at `99b06b44`: `MOU_SERIES=hem MOU_FROM=2001 MOU_RUNS=96 MOU_VARIANT="blunt, both walls" cargo test -p mou-core --release --test gpu_touch_abito -- how_often_the_drags_leave_a_knot --exact --ignored --nocapture`, once with `MOU_FREE=1` and once without; the look every 2 substeps is `MOU_FREE=1 MOU_LOOKS=2`. At the tip the same command is the base, and its `SPAN` lines say how far from the hand. The control: `MOU_JITTER=300 MOU_SEEDS=5,17,121,217,412` (the other known seeds want `MOU_FABRIC` and `MOU_VARIANT` of the table of 2026-12-28). The falls: `-- what_the_falls_come_to --ignored --nocapture` on the two builds, and compare the lines.

## The step made cheaper, with the same bytes (2026-12-29)

Where the time of `sim.solve` went, one pass per group of dispatches with its own timestamps, the least of every group over five alternated runs (Apple M6, shared with other work). Splitting the pass costs some 9%: the trousers at 54 are 10.1 here and 9.25 as the product runs. ms a frame at the 95th percentile of the fall, two steps a frame:

| Garment | Before | After |
| --- | --- | --- |
| Dress 44 | 7.9 | 6.1 |
| Trousers 54 | 10.1 | 6.7 |
| Dress 44, hem flounce | 8.9 | 6.8 |
| Dress 54, hem flounce | 10.2 | 7.6 |
| Dress 54, armhole flounce | 9.4 | 7.2 |
| Overalls 54, neckline flounce | 12.1 | 8.8 |

The positions at step 100 and at rest are the same bytes, before and after, on all six.

- **The tapes** (`band.wgsl`): one invocation walked the loop, 36 µs a substep for the 68 vertices of the waist of the trousers. A workgroup shares the walk: 7.
- **The lists** (`near_main`, `near_edges_main`): the slow frames are those that make them, up to six times on the trousers. A row of cells along x read as one stretch, two loops in turn, cells half as large for the edges: the rows of the edges 395 → 210 µs, those of the vertices 124 → 65.
- **The end of a substep** (`finish.wgsl`): five dispatches of 16 µs in one of 9, with a skin and nothing in the hand.

Building the table was never the cost: some 20 µs of the 550 of a refresh.

**Workgroup memory allocates.** wgpu 30 fills a `Vec` again each time a pipeline that has some is set (`wgpu-hal`, `metal/command.rs`, `set_compute_pipeline`): a block a substep, over the bound of `app_cloth_no_alloc`. The tapes share through `delta`.

**Tried and dropped, no gain:** the last colours of the strain and of the links in one dispatch; two loops in turn in `touch_edges_main`, and writing there only what changed; cells a third as large (slower than a half).

**What half cells lose.** Cells hold cloth up to 1.25 times its length. Beyond that some pairs are out of them, and more with halves, two on each side, than with whole ones, one on each side: they reach less far past what is promised. Scenes of the tests pulled along the cloth, of a hundred pairs (`tests/gpu_near.rs`):

| Pulled | Vertices, halves | Vertices, whole | Edges, halves | Edges, whole |
| --- | --- | --- | --- | --- |
| 2 | 99.5 | 99.6 | 99.9 | 99.9 |
| 2.5 | 94.3 | 97.5 | 98.0 | 98.6 |
| 3 | 99.4 | 99.6 | 97.9 | 100 |

The vertices have whole cells: the same cover as before, and 3 to 6 µs less a refresh than with halves. **The edges keep halves**: whole ones cost 20 to 36 µs a refresh, and with both whole the 95th percentile was 0.03 ms more on the dress at 44 and 0.16 to 0.18 on the trousers, the overalls and the dress with its flounce, for half a pair in a hundred on cloth two and a half times its length. Halves three on each side keep nearly everything (99.7 and 100) and cost 0.2 to 0.6 ms.

**What is left:** the strain is now the largest part, 27 µs a substep in ten to twelve dispatches, one a colour.

**`LOAD_MOST`, a proposal, not done.** Five runs each, the limit lifted, same way of measuring (so some 9% high):

| Load | ms | Garment |
| --- | --- | --- |
| 7765 | 8.8 | Overalls 54, neckline, 80 mm, twice |
| 8981 | 7.6 | Dress 54, hem, 80 mm, twice |
| 9277 | 7.5 | Wheel skirt 54, 120 mm, three times |
| 9841 | 8.6 | Dress 44, hem, 120 mm, three times |
| 9978 | 7.9 | Dress 54, hem, 80 mm, three times |
| 10292 | 7.8 | Wheel skirt 54, 150 mm, three times |
| 11211 | 7.9 | Dress 54, hem, 120 mm, three times |
| 12208 | 9.6 | Dress 54, hem, 150 mm, three times |
| 12365 | 10.1 | Long dress 38, hem, 80 mm, twice |

The line is 3.8 ms + 0.46 a thousand (it was 3.6 + 0.64). 8 ms as the product runs are some 8.7 here: a load of 10,700 on the line, and **10,000** with room for those above it. The rule written at `LOAD_MOST` ("no more than the trousers at 54 without one") would have to change with it: the trousers now take less than the dress with its flounce. To be measured again on a quiet Mac first.
## The hand: where a hard drag crosses the cloth (2026-12-29, afternoon)

**The base again.** `hem`, seeds 2001–2096, at `c92ea7f1`: X 13 of 96, K 1, one run never at rest, as written above, run for run.

**What goes through what** (`gpu_touch_abito how_the_hand_crosses_the_cloth`: the run again a substep at a time up to the first crossing with the cloth held; 13 crossings of 11 known runs). No pair was missing from a list, and the hand held none of them through another layer. They are of two kinds:

- **A vertex thrown to and fro in a pressed fold** (8 of 13: seeds 2019, 2026, 2037, 2041 twice, 2053, 2054, 2092). One vertex that the hand does not hold, 2 to 5 mm from one it holds, has a load of 75 to 548 (a row of 16 holds 16 at rest), is repaired by 0.8 to 1.4 mm a substep that stops no approach, and goes 1.2 to 1.7 mm a substep, one way in one substep and back in the next, farther each time, until it is on the other side of a triangle or of an edge that is in its row, on the right side, and pushing. The pair is listed and seen: the contact loses.
- **A fold tighter than a ring** (4 of 13: seeds 2010, 2052, 2088, 2095; and 2019 besides). A vertex goes through a triangle within a ring of it on the garment, which no row may hold (AC-D4): slowly, 0.05 to 0.7 mm a substep, with a load of 2 to 40. The cloth is folded flat on itself along an edge of the mesh and goes on.
- One is a pair of edges almost along each other (2026, the second), where the contact of edges comes and goes (`EDGE_ACROSS`).

**What the hand was doing.** Pulling: the target 90 to 290 mm away, at the end of its leash, so every vertex held is pushed its whole 0.25 mm in every substep. Of the 11 to 14 vertices it holds, 2 to 13 were giving (`grab::step_max`), each for itself; the most pressed of them was repaired by 0.07 to 0.7 mm, the vertex that goes through by ten times that. The hand reads what it holds, and the fold that is thrown about is beside it.

**What the hand could have read** (`FELT` lines of the same probe: the most of the repair that stops no approach, in every substep of the forty steps before the crossing).

| Seed | Of the vertices held | Of those and the ring round them | Of the cloth in the rows of the contact of the vertices held | Of the whole garment |
| --- | --- | --- | --- | --- |
| 2092, the thirty steps before | 0.06–0.18 | 0.06–0.21 | **0.15–0.38** | 0.16–0.38 |
| 2054, the four steps before | 0.07–0.33 | 0.12–0.33 | **0.13–1.20** | 0.14–1.20 |
| 2053, the thirteen steps before | 0.07–0.18 | the same | 0.07–0.41 | the same |
| 2037, the ten substeps before | 0.02–0.32 | the same | 0.03–1.03 | the same |

(The third column was read with the ring besides; the probe now leaves the ring out of it, as the hand of the product does.)

The most pressed vertex of the whole garment is, step after step, one within reach of the hand: a corner of a triangle in the row of a vertex held. A garment nobody touches has none: over the last second of a fall of ten seconds the most is 0.0000 mm on all ten garments of `how_pressed_the_cloth_at_rest_is`.

**Why the vertex is thrown.** A vertex between two layers that are less than two thicknesses apart cannot be a thickness from both. The plain mean of its contacts puts it in the middle at once. With the weights that grow with the depth (`deep_weight`, 1 up to half the thickness and 16 at the whole) the step is `x' = x + (W_A·d_A − W_B·d_B) / (W_A + W_B)`, and in the middle of a slot whose walls are each `d` > 1 mm inside the thickness its slope is `−W'·d / W(d)` = `−15·d / (1 + 15·(d − 1))`: −15 at 1 mm, −4.5 at 1.2, −1.9 at 2. Over 1 in size everywhere: the vertex goes to the other side and farther each time. That is the swing seen above, with the loads that go up and down with it (95, 163, 100, 153, 100, 203, … in seed 2026). Worked out on paper and seen in the substeps; not proven by taking the weights away, which would change every fall.

### The measure, fixed before the run

Written and committed before any run on the seeds below.

- **Series**: `hem`. **Seeds**: 3001–3192, new, 192 runs an arm, Tela, the skin of the product ("blunt, both walls"), `abito` 44.
- **Arms**: the tree of this commit, where `crates/mou-sim` is byte for byte `c92ea7f1` (its binary gives the runs of 2001–2096 digit for digit), and the cure, on the same seeds.
- **Outcome**: X, runs with pairs that cross at some count of every ten steps, as above. Also written, not judged: runs with pairs that cross after some step (every step is now counted: `every step` in the `RUN` lines), K, runs that never rest.
- **Test**: exact McNemar on the seeds where the two arms differ, two-sided.
- **Guards**: how far a vertex is carried (median within a tenth of the base); the lag behind the hand (`how_the_cloth_follows_the_hand`, medians and 95th percentiles within a tenth or 1 mm); the longest side; `app_grab`, `app_cloth`, `gpu_touch_*`, `app_cloth_no_alloc` within its limit; the falls of `what_the_falls_come_to` the same hashes.
- **Rule**: the cure stays if X drops with p < 0.05, K does not rise and no guard is worse. Otherwise it is taken back and what was learned is written here.
- **Pilots, not counted**: seeds 2501–2548 (base 7 of 48 with X).

### The cure: the hand gives as one, for the cloth within its reach

`grab::felt`, `grab.wgsl`. Before, every vertex held gave for itself, by its own repair that stopped no approach. Now the hand reads one number in every substep, the largest such repair among the vertices it holds and the corners of every triangle in their rows of the contact, and every vertex it holds is pulled by `step_max` of it: whole up to 0.02 mm, nothing from 0.12 mm, the thresholds of before. Nothing else changes: the contact, its lists and its weights are as they were, and a garment that is not held runs no pass of the hand.

The hand needs the rows of the contact and the triangles for it, two buffers more in its bind group (`Grab::bind`, `ClothState::hand_feels`): no dispatch more. Every entry of the list works out what it feels and leaves it in the padding of its own entry; past a `storageBarrier` each reads what the others left and takes the most. The list is the work of one workgroup, so the barrier holds for all of it. Two other ways were tried and give the same runs to the digit. Memory of the workgroup: a pipeline that has some costs wgpu an allocation at every `set_pipeline` on Metal (`set_compute_pipeline` of wgpu-hal 30 takes the vector of the sizes and fills a new one), and the frame held went from 1 880 blocks to 1 940, over the bound of `app_cloth_no_alloc`. Every invocation for itself: no allocation, and four times the time (below).

**The measure** (as fixed above; `hem`, seeds 3001–3192, 192 runs an arm, paired).

| | Base | Cure | Only the base | Only the cure | Both | Exact McNemar, two-sided |
| --- | --- | --- | --- | --- | --- | --- |
| X, pairs that cross at some count of ten steps | 28 of 192 | 10 of 192 | 24 | 6 | 4 | p = 0.0014 |
| Pairs that cross after some step (not judged) | 56 | 16 | 45 | 5 | 11 | p = 4 × 10⁻⁹ |
| K, knotted at the end | 4 | 0 | 4 | 0 | 0 | p = 0.12 |

Pairs that cross, counted after every step and summed over the runs: 12 252 and 797. Runs never at rest: 1 and 0. The rule is met: X drops with p < 0.05, K does not rise, no guard is worse. The cure stays.

**The guards.**

| | Base | Cure |
| --- | --- | --- |
| A vertex carried, mm: median, least | 329, 232 | 322, 221 |
| The longest side over its length on the paper: median, most | 1.239, 1.299 | 1.241, 1.293 |
| The fastest vertex, mm/s: median | 2 588 | 2 584 |
| The step of the rest: median | 374 | 371 |
| The lag behind the hand (`how_the_cloth_follows_the_hand`) | out and up: median 1.06 mm, 95% 46.70, carried 269; to and fro: 10.45, 43.51, 137 | the same to the digit |
| The falls (`what_the_falls_come_to`, ten garments) | ten hashes | the same ten |
| The frame held, blocks (`app_cloth_no_alloc`, release) | 1 880 | 1 880 |

In a pull with nothing in the way the hand feels nothing and the cloth follows as before, to the digit. Green in release with the cure as it is: `grab`, `gpu_grab`, `gpu_state`, `gpu_touch`, `gpu_solver`, `gpu_solver_no_alloc` and `wgsl_valid` of `mou-sim`; `app_grab`, `app_cloth`, `app_cloth_no_alloc`, `app_touch` and the three tests of `gpu_touch_abito` that are not ignored. Of the ignored, `the_hem_pulled_up_from_every_side` and `the_dress_dragged_about_many_times` are green with the shader of every invocation for itself, whose runs are the same. Clippy on `mou-sim` and `mou-core` with every target, and the check for `wasm32-unknown-unknown`, are clean.

**The time** (`the_fall_of_the_dress_with_the_contact_is_timed`: a step of the dress with the contact, 30 substeps, the least of 420, ms; four runs each, three of the memory of the workgroup). Five agents share the machine, so only the least means something, and the step with no hand moves by 0.1 ms from one quarter of an hour to the next: read the difference within a row.

| | No hand | A hand of 64 vertices | More | A hand of 16 | More |
| --- | --- | --- | --- | --- | --- |
| Base | 2.32–2.37 | 2.33–2.39 | −0.02 to 0.06 | not measured | |
| The cure as it is | 2.33–2.35 | 2.49–2.51 | 0.14 to 0.17 | 2.41–2.43 | 0.08 |
| Memory of the workgroup | 2.32–2.39 | 2.45–2.53 | 0.12 to 0.13 | not measured | |
| Every invocation for itself | 2.26–2.27 | 2.89–2.92 | 0.62 to 0.65 | 2.43–2.47 | 0.16 to 0.20 |

The hand held 8 to 14 vertices in the runs looked at: about 0.08 ms a step more while the cloth is held, 0.16 ms a frame at two steps, where two steps are 4.7 ms here and the plan gives the simulation 8. Nothing more when the cloth is not held. No bench of criterion has a frame held; none was run.

**What is left** (the ten runs of the cure with X, the first crossing of each a substep at a time). Eight are the fold tighter than a ring (3013, 3074, 3090, 3112, 3129, 3132, 3134, 3184): a vertex in or beside the cloth held goes through a triangle within a ring of it, which is in no row; the hand felt 0.00 to 0.15 mm, since there is nothing for the contact to tell it. One is a pair of edges that no row had, 131 mm from the hand (3092). One begins after the release (3130). None is a pair in the lists pushed through beside the hand, which were eight of the thirteen of the base looked at. The next cure is for the fold within a ring, and it is not the hand's: the cloth folds flat on itself along an edge of the mesh where the contact does not look and the strain lets it.

**Not done.** The cloth was not pulled by hand in the application: whether the hand that stops in a pressed fold feels right is for a person to say (the pointer goes on, the cloth waits until the fold is free). Only the dress in Tela on size 44 was measured, and only the `hem` series. The weights that grow with the depth, which throw the vertex, are as they were: the cure keeps the hand from feeding them, it does not make the contact of a pressed fold stable.

**To do it again.** `MOU_SERIES=hem MOU_FROM=3001 MOU_RUNS=192 MOU_VARIANT="blunt, both walls" cargo test --release -p mou-core --test gpu_touch_abito how_often_the_drags_leave_a_knot -- --exact --ignored --nocapture` at `a8e18229` (the cure) and at `bcaf06ee` (the base), then compare the `RUN` lines seed by seed. The checks of the binaries: the base binary gave the run of seed 2019 digit for digit as the tree before the probes (that one run, not all of 2001–2096 as the paragraph of the measure says); the 192 runs of the cure were made with the number shared in memory of the workgroup, and the shader as it is gave the same `RUN` lines for sixteen of them (3001–3008, 3013, 3023, 3063, 3074, 3090, 3100, 3120, 3150), as did the shader with every invocation for itself for fourteen.
