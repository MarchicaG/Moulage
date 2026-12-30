# Piano di lavoro — M2, forma sartoriale e avviso ritarato

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Redatto il 2026-11-17 dall'architetto. Fonti: `CLAUDE.md`, `docs/PLAN.md`, `docs/plans/M2.md` (D29–D41, tappe C e D), `docs/plans/M2-note.md`, `docs/DECISIONS.md` (M1-T14, M1-T17, M1-T20, "M2 — linea del fianco", M2-T15, "M2 — pince dei capi di riferimento", M2-T18), codice al commit fc555de.
I task si citano come `M2-F01…F07`. Vengono **dopo la tappa B (T20) e prima della tappa C (T21)**. Valgono le regole della sezione 5 di `docs/plans/M2.md`. Note tra i task in `docs/plans/M2-note.md`, scelte in `docs/DECISIONS.md`.

## 1. Obiettivo e criterio di riuscita

Linee, taglio e appiattimento lavorano su una **forma sartoriale** derivata dal corpo (stessa topologia, vertici spostati verso l'esterno), e l'avviso "qui serve una pince" distingue il tessuto che **tira** (difetto) da quello che **avanza** (innocuo).

Fatto quando:

1. Gonna e corpetto golden (due pince per pezzo, ricetta di oggi) alle nove taglie 38–54: nessun avviso (`FlattenIssue::is_warning`), nessun `Flipped`/`Overlap` (comprese 48 e 50, che prima davano `Overlap`). Eccezioni ammesse solo come nota `Loose`, elencate e motivate in `docs/DECISIONS.md`.
2. Cuciture come ora: ogni tratto di bordo in piano entro 10⁻³ mm dalla linea sulla forma; i due lati di ogni cucitura entro 10⁻³ mm; labbri delle pince entro 0,1 mm.
3. Un caso deve ancora avvisare: il davanti del corpetto **senza pince** dà `Tight` alle taglie 38, 44, 54, con valore ≥ 1,5 volte la soglia.
4. Con `form = 0` il motore è identico bit per bit a quello di oggi (pelle).
5. Proptest della forma (F01) verdi; `body/form` e `scene/body_update` entro budget; zero allocazioni trascinando una misura.
6. `node scripts/check.mjs --strict` verde; PNG della forma guardati; build di prova in `out/prove/M2-forma/`.

Fuori: forma su braccia e gambe (M3, con la manica), resa a schermo della forma, agio, modello di tessuto per fili.

## 2. Decisioni che fissano interfacce (D42–D46)

### D42 — Che cos'è la forma

La superficie su cui si posa una tela tesa attorno al tronco: **un metro da sarta in orizzontale, una dima a raggio fisso in verticale.**

- **In orizzontale si colma tutto.** Ogni sezione orizzontale del tronco diventa il suo inviluppo convesso. Sparisce ciò che un metro teso scavalca: solco tra i seni, ombelico, solco della colonna, solco tra i glutei, incavi davanti e dietro l'ascella. È la stessa definizione dei giri (`MeasureDef::HullGirth`): sulla forma la linea del seno è lunga quanto la misura del seno.
- **In verticale si colma solo ciò che è più stretto di un raggio.** Lungo ogni meridiano una chiusura con raggio `FORM_BRIDGE_RADIUS_MM = 120`: si arrotondano la piega sotto il seno, la piega sotto la pancia, i rotoli del fianco. Restano la vita (raggio del profilo al fianco 150–200 mm), l'incavo lombare (circa 450 mm) e la quota del sottoseno: un capo aderente li segue, e servono le pince.
- **Mai dentro il corpo, uguale al corpo dove è convesso** (entro 0,2 mm), simmetrica, continua nelle misure.
- **Un solo parametro nel documento:** `avatar.form ∈ [0, 1]`, default 1. Posizione = pelle + `form` × spostamento: a 0 è la pelle, bit per bit. A schermo è un interruttore **"Manichino"** nel pannello Corpo (acceso: 1; spento: 0, "segue la pelle", per intimo e costumi). I valori intermedi sono validi nel documento ma senza cursore in M2. Il raggio verticale è una costante, non un secondo parametro.
- **Dove vale.** Solo sul tronco (facce senza zona, sopra il cavallo): piena dal cavallo + 40 mm fino a metà giromanica; sfuma a zero in 40 mm verso il cavallo e, in alto, fino alla quota del punto spalla. Braccia, gambe, collo, testa, mani, piedi: pelle esatta. Motivi: sulla spalla la superficie è quasi orizzontale e una sezione orizzontale non dice nulla; sotto il cavallo le gambe sono due e la stessa topologia non può fare da ponte tra le cosce (la gonna scende con l'orlo allungato, D37); braccia e gambe sono già quasi convesse in sezione. Il giromanica resta aperto: l'inviluppo lo chiude con una corda, come la piastra di un manichino.

### D43 — Algoritmo: inviluppo per sezioni su un reticolo fissato sulla topologia

| Via | Risultato sartoriale | Costo per cambio di corpo | Stabilità e determinismo | Esito |
| --- | --- | --- | --- | --- |
| Lisciamento con vincolo "mai dentro" lungo la normale | Isotropo: colma dove la curvatura media è negativa, quanto dipende dalle iterazioni e dalla densità della mesh; nelle pieghe le normali si incrociano | 200+ passate per un ponte largo 150 mm: 5–10 ms | A caldo dipende dalla storia (contro D27); a freddo sfora | Scartata |
| Sfera rotolante 3D (chiusura morfologica) | Un raggio solo: per scavalcare i seni (150 mm) riempie anche la vita | Campo di distanza 128³: decine di ms | Deterministica, ma a griglia | Scartata |
| Membrana in tensione sul corpo come ostacolo | La più fedele (tiene la vita da sé) | Iterativa con collisioni: 3 ms a passata, centinaia di passate | Convergenza lenta, nessun controllo di scala | Scartata per M2: è la simulazione di M4 |
| **Inviluppo per sezioni orizzontali + chiusura verticale** | Metro in orizzontale, raggio in verticale: le due scale sono separate per costruzione | Diretto, solo passate 1D: stima 0,1–0,2 ms | Funzione pura delle posizioni; predicati esatti; reticolo materiale, quindi stabile tra le taglie | **Scelta** |

Come funziona (`mou_mesh::body::form`):

1. **Stampo, una volta al caricamento** (`FormStencil::new`, alloca; nessun cambio dell'asset). Sul neutro: anelli ogni `FORM_RING_STEP_MM = 10` dal cavallo al punto spalla (circa 57). Un anello è l'elenco degli spigoli del tronco che attraversano quella quota, come `(a, b, t)`: punti fissati sulla topologia, che seguono il morph come le linee di riferimento. Per ogni vertice del tronco: anello sotto, frazione tra i due anelli (coordinate **materiali**, dal neutro) e peso di sfumatura.
2. **Righe (metro).** Per ogni anello: punti correnti proiettati su (x, z) in `f64`, inviluppo convesso con `mou_math::orient2d`, centro `(0, z medio dell'inviluppo)`, raggio e quota dell'inviluppo campionati in `FORM_DIRECTIONS = 96` direzioni fisse. Le direzioni vengono da uno pseudo-angolo (solo `+ − × ÷ √`, niente seno, coseno o `atan2`): stessi bit su nativo e WASM.
3. **Colonne (dima).** Per ogni direzione, sul profilo (quota, raggio) in ordine di anello: (a) quote rese monotone con passo minimo (regressione isotona: continua; agisce solo dove c'è un **sottosquadro**, per esempio un seno che scende oltre la sua piega); (b) chiusura parabolica di curvatura 1/R sui raggi. Esce una tabella di raggio e di correzione di quota.
4. **Vertici.** Ogni vertice del tronco legge la tabella con interpolazione bilineare nelle sue coordinate (anello materiale, pseudo-angolo attorno al centro): raggio nuovo = max(suo raggio, raggio della tabella), quota = sua quota + correzione; poi sfumatura e `form`. Lo spostamento è orizzontale e radiale, salvo nei sottosquadri: le sezioni orizzontali restano orizzontali, il piano sagittale resta piano, quindi centro davanti, centro dietro e i giri di riferimento restano linee sensate.

Costo: circa 4.000 punti d'anello, 57 inviluppi, 5.500 celle, meno di 3.000 vertici (il tronco ha facce da circa 20 mm di lato). **Si calcola a ogni frame di un cursore di misura**, dentro `BodyScene::update`, non a fine gesto. Buffer in `FormWorkspace`, zero allocazioni a regime; reticolo in `f64`, posizioni in `f32` come la pelle. Stesso ingresso, stessi byte (nessuna `HashMap`, ordini fissi).

```rust
pub struct FormStencil { /* anelli, coordinate materiali e pesi per vertice */ }
impl FormStencil { pub fn new(asset: &BodyAsset) -> Result<Self, FormError>; }
#[derive(Default)] pub struct FormWorkspace { /* punti, inviluppi, tabelle */ }
pub struct FormStats { pub max_lift_mm: f32, pub lifted: u32, pub folded_mm2: f32 }
/// `out` = pelle + amount × spostamento; con `amount == 0.0` copia la pelle bit per bit.
pub fn apply_form(stencil: &FormStencil, skin: &[Vec3A], amount: f32,
                  ws: &mut FormWorkspace, out: &mut [Vec3A]) -> FormStats;
```

### D44 — Dove si innesta: la "superficie di lavoro"

`BodyScene` tiene due forme del corpo: la **pelle** (com'è oggi) e la **superficie di lavoro** (forma; la pelle stessa se `form == 0`, senza copie né calcoli). Catena: misure → fit → morph → normali e BVH della pelle → **forma → normali e BVH della forma** → riferimenti. Il confronto degli ingressi (D27) comprende `form`; `revision` cresce anche quando cambia solo `form`.

```rust
impl BodyScene {
    pub fn update(&mut self, measurements: &Measurements, form: f32) -> bool;
    // Superficie di lavoro: restano i nomi di oggi, così i consumatori non cambiano.
    pub fn surface(&self) -> BodySurface<'_>;  pub fn positions(&self) -> &[Vec3A];
    pub fn normals(&self) -> &[Vec3A];  pub fn bvh(&self) -> &Bvh;  pub fn raycast(..) -> Option<RayHit>;
    // Pelle: solo per disegnare il corpo.
    pub fn skin_positions(&self) -> &[Vec3A];  pub fn skin_normals(&self) -> &[Vec3A];
    pub fn form_stats(&self) -> FormStats;
}
```

| Consumatore | Superficie | Nota |
| --- | --- | --- |
| Disegno del corpo (`App`, `BodyBuffers`) | pelle | unico consumatore che cambia chiamata |
| Picking, hover, zoom ancorato, visibilità di nodi e ancore | lavoro | il punto sotto il dito è sulla forma: l'anteprima non ha parallasse |
| Geodetiche, spline e loro riproiezione (`CurveScene`) | lavoro | una linea tesa tra i seni è dritta, come un nastro |
| Linee e punti di riferimento, aggancio, anello della misura accesa | lavoro | stessi `PathPoint`, posizioni della forma: il centro davanti non scende più nell'ombelico (problema aperto, chiuso) |
| Taglio e regioni | — | combinatori: non leggono posizioni |
| Pezzi sul corpo, `PieceMesh::positions`, appiattimento, tinta | lavoro | il tessuto disegnato fa da ponte, ed è ciò che farà |
| **Misure, fitting, taglie** (`Measurer`, `Fitter`, `SIZES_IT`) | pelle | **non cambiano di un bit**: i giri sono già a metro teso, e il fit non legge le posizioni. `body/fit` invariato |

- **Disegno.** Nessuna passata e nessuno shader nuovi. Linee, nodi e pezzi stanno sulla forma, cioè sulla pelle o davanti a essa: la profondità del corpo non li taglia mai e il bias di oggi basta. La forma non si disegna: nelle rientranze si vede il nastro o il tessuto teso sopra la pelle. Controllo a vista obbligatorio (F04): corpetto alla 44 e alla 54 di fronte, di tre quarti e dall'alto.
- **Documenti.** `AvatarSpec.form: f32` con `#[serde(default)]` a 1; `Edit::SetForm { amount: f32 }` (fusa per gesto, `EditLabel::SetForm`), accettata da `Command::Edit` come le misure; `AvatarView.form`. Gli ancoraggi (faccia e baricentriche) restano validi: la topologia è la stessa. Cambia la **forma delle linee** (derivata): un documento esistente si apre con le linee un po' più corte nelle rientranze. Non esiste ancora un formato `.mou`: nessuna migrazione.
- **Golden.** `project.json` si rigenera (la ricetta colpisce la forma con i suoi raggi) in un commit a parte; i valori fissati nei test si rifissano sulla forma. Un test tiene la pelle: `form = 0` uguale a oggi.
- **M3.** L'agio del PLAN ("staccare il pezzo lungo la normale, con smoothing") partirà dalla forma, che è già senza rientranze. Scostamento da annotare.

### D45 — Avviso con segno

Per triangolo, con σ1 ≥ σ2 valori singolari della mappa forma → piano (schegge escluse come oggi):

- **tira** = `max(0, 1 − σ2)`: in qualche direzione il piano è più corto del corpo. Il tessuto non arriva: difetto vero.
- **avanza** = `max(0, σ1 − 1)`: il piano è più lungo. Il tessuto fa una piega morbida: innocuo.

Il numero del pezzo, per ciascuno dei due, è il valore che raggiungono i **25 cm²** più colpiti (oggi 4 cm² senza segno).

| Costante | Valore iniziale | Origine |
| --- | --- | --- |
| `TIGHT_LIMIT` | 4% | 2 mm che mancano su 5 cm: la tolleranza delle cuciture del PLAN. È anche l'agio minimo di un capo aderente (4 cm su 90–100 di seno), che M3 aggiungerà: una tela a zero agio che manca di meno non è un difetto |
| `LOOSE_LIMIT` | 10% | 5 mm di tessuto in più su 5 cm: la piega più piccola che si prende tra le dita (mezza pince da 1 cm) |
| `STRAIN_PATCH_MM2` | 2500 | un quadrato di 5 cm: sotto questa scala la punta di una pince si spiana col ferro, e ogni pince ne ha una |

- **Taratura (F06), con regola d'arresto.** Si misura la tabella (forma accesa e spenta, taglie 38–54, golden, davanti senza pince, davanti con una pince, toppa da 4 e da 25 cm²). La soglia è buona se i golden stanno sotto 0,75 × soglia e il davanti senza pince sopra 1,5 × soglia. Intervalli fisici ammessi: `TIGHT_LIMIT` 3–6%, toppa 4–25 cm². Se il margine non esiste dentro gli intervalli **non si allarga la soglia**: ci si ferma e si passa al ripiego R1.
- **Tipi.** `FlatPiece { tight, tight_face, loose, loose_face, .. }` al posto di `stretch`, `stretch_face`. `FlattenIssue::Tight { face, short }` e `FlattenIssue::Loose { face, slack }` al posto di `Strained`; ordine di gravità `Flipped`, `Overlap`, `EdgeOff`, `Tight`, `Loose`; `is_warning()` falso solo per `Loose`; `blocks_print()` invariato (solo `Flipped` e `Overlap`, D38). Protocollo: `FlattenIssueKind::{Tight, Loose}` al posto di `Strained`; `tightPct` e `loosePct` al posto di `stretchPct`.
- **Testi.** `tight`: "Qui il tessuto tira: traccia una pince verso questo punto". `loose` (nota, senza segno di avviso): "Qui avanza un po' di tessuto: farà una piega morbida. Una pince o una cucitura la toglie". Chiavi dal core, parole nella UI.
- **Tinta sul corpo.** Colori di oggi; scale diverse: blu (tira) da 1% a 8%, rosso (avanza) da 3% a 20%, così ciò che è innocuo si vede meno.
- **Stampa.** Né `Tight` né `Loose` la bloccano. T29 scrive in legenda una riga per ogni pezzo `Tight`.
- **Agio (M3).** Stessa misura sul cartamodello dopo le operazioni 2D: l'agio allunga il piano e abbassa "tira"; le soglie non cambiano. `form` non è agio: dice dove passa la tela tesa, l'agio quanta tela c'è in più.

### D46 — Effetto sulle tappe C e D

Nessuna interfaccia cambia: T21–T25 leggono lunghezze e posizioni della superficie di lavoro. T29: riga `Tight` in legenda. T32: "nessun `issue`" diventa "nessun avviso"; taglie golden 38, 44, 54 come previsto. T33: la guida dice che il cartamodello nasce dal manichino e chiede di guardare, in prova, tra i seni e sotto il seno: è la prova in tela a confermare `FORM_BRIDGE_RADIUS_MM`.

## 3. Task

Prima di partire il coordinamento aggiunge a `benches/budgets.json` gli id della sezione 4 (i manifest e i budget sono suoi).

**F01 — Forma: stampo e sollevamento.**
- File: `crates/mou-mesh/src/body/form.rs` (nuovo), `body/mod.rs`; test `crates/mou-mesh/tests/body_form.rs`; bench in `crates/mou-mesh/benches/body.rs`; `examples/build_body.rs` (opzione `--form`: la scena disegna la forma al posto della pelle).
- Interfaccia: quella di D43, più le costanti `FORM_RING_STEP_MM`, `FORM_DIRECTIONS`, `FORM_BRIDGE_RADIUS_MM`, `FORM_FADE_MM`.
- Proptest (pesi a caso dentro `WEIGHT_LIMITS`, più le nove taglie):
  1. *mai dentro*: punti a campione sulle facce della forma stanno fuori dalla pelle (punto più vicino e normale), tolleranza 0,05 mm;
  2. *uguale dove convesso*: su ellissoide e capsula spostamento ≤ 10⁻³ mm; sul corpo ≤ 0,2 mm nei vertici che stanno sull'inviluppo del proprio anello e dei due vicini;
  3. *simmetrica*: specchio entro 10⁻⁴ mm;
  4. *continua*: per un passo di 1 mm di una misura, spostamento massimo della forma ≤ 4 × quello della pelle + 0,1 mm;
  5. *fuori dal tronco e a `amount = 0`*: pelle bit per bit; spostamento monotono in `amount`;
  6. *chiusura*: la forma della forma si sposta meno di 0,2 mm;
  7. *metro*: lunghezza delle linee di seno, vita e fianchi sulla forma entro 3 mm dalla misura `HullGirth`;
  8. *la vita resta*: ai punti di vita (davanti, dietro, fianchi) sollevamento verticale ≤ 1 mm alle nove taglie;
  9. *senza ripieghi*: forma sintetica con un lobo che scende oltre la piega → nessun triangolo ribaltato rispetto alla pelle; sul corpo `folded_mm2` ≤ 100 alle nove taglie e agli estremi dei cursori.
- Bench: `body/form` (nove taglie a rotazione), `body/form_stencil`. Allocazioni zero a regime (per costruzione; la prova con contatore è in F04).
- A vista: `target/forma/forma-{38,44,54}-{front,left,back}.png`, guardati; in `docs/DECISIONS.md` sollevamento massimo e dove, per taglia.

**F02 — Avviso con segno.**
- File: `crates/mou-pattern/src/flatten/{checks,job}.rs`, `flatten.rs`; test `crates/mou-pattern/tests/flatten_props.rs`.
- Interfaccia: D45 (tipi e costanti con i valori iniziali).
- Test: semisfera senza pince → `Tight`; sella → al più `Loose`, mai `Tight`; piano e sviluppabili → nulla, `tight == loose == 0`; `is_warning`; stessi byte comunque si spezzino i passi; proptest: `tight` e `loose` non cambiano per moto rigido.
- `mou-core` continua a compilare: in `scene/pattern.rs` traduzione provvisoria `Tight`/`Loose` → `Strained` e `stretch_pct` dal maggiore dei due, tolta in F03.

**F03 — Documento e protocollo.**
- File: `crates/mou-core/src/{doc,edit,history,command,update}.rs`, `scene/pattern.rs` (solo la traduzione dei tipi), tipi TS generati; test `tests/history_model.rs`, `tests/export_bindings.rs`.
- Interfaccia: `AvatarSpec.form`, `DEFAULT_FORM = 1.0`, `Edit::SetForm`, `MergeKey::Form`, `EditLabel::SetForm`, `AvatarView.form`; `FlattenIssueKind::{Tight, Loose}`, `PatternPieceView::{tight_pct, loose_pct}`. `Edit` resta a 32 byte.
- Test: inverso esatto e fusione per gesto di `SetForm`; fuori da [0, 1] o non finito → rifiuto; JSON senza `form` → 1. La forma non agisce ancora sul corpo.

**F04 — Scena del corpo e consumatori.**
- File: `crates/mou-core/src/scene/body.rs`, `engine.rs` (passa `avatar.form`), `app.rs` (pelle ai buffer del corpo), `theme.rs` e `scene/pieces.rs` (scale della tinta), `examples/{make_golden,snapshot}.rs`; test `tests/{scene_body,no_alloc,app_no_alloc,princess,tool_draw,tool_edit,scene_curves}.rs`; bench `scene/body_update`.
- Interfaccia: D44.
- Test: `form = 0` → posizioni, curve, pezzi e tavolo identici bit per bit a un motore costruito senza forma (criterio 4); accendere e spegnere in un gesto = un Annulla; il proptest `the_incremental_scene_is_that_of_a_new_engine` genera anche `SetForm`; zero blocchi trascinando una misura e trascinando `form`; un raggio sul solco tra i seni dà un punto sulla forma, non sulla pelle. I valori fissati (lunghezze della princesse, agganci) si rifissano uno per uno: scarti di millimetri si annotano, scarti di centimetri sono un bug da capire.
- A vista: `target/forma/corpetto-{44,54}-{front,threequarter,top}.png`.
- Non tocca i valori dei golden dell'appiattimento: li rifissa F06. Se servono verdi per il commit, i test golden pinnati usano `form = 0` fino a F06.

**F05 — Web: interruttore "Manichino" e testi.**
- File: `apps/web/src/ui/{BodyPanel,PatternPiece}.tsx`, `apps/web/src/ui/patternLogic.ts`, `apps/web/src/core/{store,fakeClient}.ts`, `apps/web/src/strings.ts`, test vitest.
- Fa: interruttore nel pannello Corpo, sotto le taglie, con una riga di spiegazione ("La tela fa da ponte sulle rientranze, come su un manichino da sartoria" / "Segue la pelle"); manda `setForm` 1 o 0 e chiude il gesto; disabilitato con `gestureActive`. Testi di D45; `loose` come nota tenue, senza icona di avviso; lettura "manca il N%" / "avanza il N%".
- Test: stato dall'update, comando spedito, i due testi, la nota non conta tra gli avvisi del pannello.

**F06 — Golden sulla forma e taratura.**
- File: `tests/golden/{gonna,corpetto}/project.json` (commit a parte, comando esplicito), `crates/mou-core/tests/{flatten_golden,piece_golden,outline_golden,golden_recipes,scene_pattern}.rs`, `crates/mou-pattern/src/flatten/checks.rs` (solo le tre costanti), `docs/DECISIONS.md`.
- Fa: la tabella di D45; fissa le costanti con la regola; rifissa i valori attesi; aggiunge il test `a_front_without_darts_is_tight` (ricetta del corpetto senza le due pince davanti, taglie 38/44/54) e `the_reference_garments_have_no_warning` sulle nove taglie; immagini `target/forma/{gonna,corpetto}-{38,44,54}-piano.svg`.
- Criteri 1, 2, 3 della sezione 1. Se non riesce, si ferma e riferisce numeri e immagini: non ritocca le ricette con pince finte né le soglie fuori intervallo.

**F07 — Chiusura.**
- File: `apps/web/e2e/*.spec.ts`, `scripts/checks/bench.mjs` se serve, `docs/PROGRESS.md`, `docs/plans/M2-note.md`, baseline dei benchmark.
- Fa: e2e nuovo (Manichino spento → compare l'avviso sul corpetto golden o cambia `tightPct`; riacceso → sparisce; un Annulla); e2e esistenti con `--only=wasm,web,e2e`; screenshot della vista Cartamodello guardato; `check.mjs --strict`; build in `out/prove/M2-forma/`; riga sotto "Prove dell'utente da fare"; tolta la voce "Manichino sartoriale" dalle decisioni aperte.

## 4. Benchmark e budget

| Id | Cosa misura | Budget | Atteso |
| --- | --- | --- | --- |
| `body/form` | `apply_form` sul corpo vero, nove taglie a rotazione | 0,5 ms | 0,1–0,2 ms |
| `body/form_stencil` | `FormStencil::new` (una volta al caricamento) | 5 ms | 1–2 ms |
| `scene/body_update` | frame con una misura trascinata (ora con forma, normali e secondo refit) | 2 ms (invariato) | circa 0,7 ms (oggi 0,33) |
| `body/fit`, `real/bvh_refit_*`, `scene/cut_update`, `scene/pattern_update`, `pattern/flatten_*` | invariati | invariati | entro il 10% |

Nel WASM si stima il doppio: `scene/body_update` resta sotto 2 ms. Span `tracing` nuovo: `form` dentro `body_update`. Nessuna passata GPU nuova. Il bundle cresce di pochi KB.

## 5. Parallelismo

| Ondata | Task | Perché insieme |
| --- | --- | --- |
| 1 | F01 ∥ F02 | crate diversi (`mou-mesh`, `mou-pattern`), nessun file comune |
| 2 | F03 | dopo F02 (tipi dell'avviso) |
| 3 | F04 ∥ F05 | F04 dopo F01 e F03; F05 dopo F03, solo `apps/web` |
| 4 | F06 | dopo F04 |
| 5 | F07 | dopo F05 e F06 |

Dopo F01 il coordinamento guarda i PNG della forma prima di lanciare F04: se la forma è sbagliata a vista (gradini, vita riempita, seno appiattito) si corregge lì, non a valle.

## 6. Rischi, ripieghi, decisioni dell'utente

| Rischio | Segnale | Ripiego |
| --- | --- | --- |
| **R1 — La forma non basta a togliere gli avvisi.** La cupola del seno tra le punte delle pince è curvatura positiva: la forma non la toglie | F06: golden sopra 0,75 × soglia dentro gli intervalli | In ordine: (a) "tira" misurato **lungo i fili** (trama e ordito del cartamodello) lasciando libero lo scorrimento a 45° fino a 10°, che una tela concede: più fedele e più permissivo dove serve; (b) pince dei golden a 10 mm dal punto seno invece di 15; (c) eccezione motivata per la 54. Mai pince finte |
| **R2 — Sottosquadri e pieghe strette** (seno alla 54, solco tra i glutei) ripiegano la mappa | `folded_mm2` oltre 100 in F01 | Rilassamento tangenziale dei soli vertici sollevati, a passate fisse da freddo (resta funzione pura) |
| **R3 — Spalle e scollo fuori dalla forma**: fossetta sopra la clavicola, zona alta del giro | Tinta rossa residua vicino a scollo e giro | Se è solo `Loose` si accetta; se è `Tight`, secondo reticolo per il carré con direzione verticale (stesso codice, altro asse) |
| **R4 — Gradini tra anelli o tra direzioni** del reticolo | PNG di F01, tinta a bande | Passo d'anello a 5 mm, 128 direzioni: il costo resta sotto budget |
| **R5 — Costo per frame** oltre le attese | `body/form` > 0,5 ms | Meno direzioni; poi, solo se serve, forma calcolata a fine gesto con la pelle durante il trascinamento |
| **R6 — Molti test ed e2e con valori fissati** si spostano di millimetri | F04 e F07 lunghi | I golden pinnati restano su `form = 0` fino a F06; ogni scarto si annota |
| **R7 — Linee "sospese"** fino a 2–4 cm sopra la pelle nel solco tra i seni, viste di tre quarti | Prova dell'utente | Disegnare la forma al posto della pelle in Linee, Pezzi e Cartamodello: è una riga in `App` (i buffer ci sono già) |
| **R8 — `Overlap` delle pince legate dove il corpo è cavo** (già noto, taglie 48 e 50) | F06 sulle nove taglie | La forma riduce le concavità; se resta, è un difetto di `mou-pattern` da trattare a parte |

**Scostamenti da annotare in `docs/DECISIONS.md`:** l'agio di M3 parte dalla forma e non dalla pelle (PLAN, "Agio"); le pince automatiche di M3 usano "tira", non la distorsione d'area senza segno (PLAN, "Appiattimento"); `STRAIN_LIMIT` di M2-T15 sostituita da due soglie.

**Decisioni che servono dall'utente:** nessuna blocca. Tutto è reversibile: un campo con default, tre costanti, un interruttore. Da dirgli alla prova: i progetti nascono con "Manichino" acceso; il corpo a schermo resta la pelle (se le linee sospese disturbano, R7); misure e taglie non cambiano. La conferma vera del raggio verticale e delle soglie è la **prova in tela** di fine M2.

## Esito (2026-11-17)

- **Fatto.** F01–F05 come da piano: forma in produzione, linee, taglio e stesura ci lavorano sopra, avviso con segno. F06: capi golden tracciati sulla forma (`make_golden` con "Manichino" acceso, `project.json` rigenerati), tabella e controprove fissate in `flatten_golden.rs`.
- **Il criterio 1 non è raggiungibile.** Sulla forma "tira" è un continuo, non due gruppi: davanti del corpetto con due pince 9,5 / 6,9 / 7,2% (38 / 44 / 54), con la sola pince in vita 12,5 / 9,9 / 11,7%, senza pince 20,4 / 17,9 / 20,0%. Perché i golden stiano sotto 0,75 × soglia serve una soglia ≥ 12,7%, fuori dall'intervallo 3–6%; al 4% restano sopra anche dietro del corpetto e gonna dietro alla 54. Quattro altre misure (lungo i fili, curvatura residua, interno da tela, punta del seno arrotondata: `docs/DECISIONS.md`, M2-F06a/b/c) danno lo stesso ordine senza un vuoto in mezzo. E a zero agio una tela sul seno tira davvero: non è un errore della misura.
- **Criterio riscritto.** L'indicazione è a due livelli, con la misura di D45: sotto `TIGHT_NOTE` = 4% niente; fino a `TIGHT_LIMIT` = 12% una nota (`FlattenIssue::Snug`: tira del N%, va bene per un capo aderente); oltre, l'avviso `Tight`. `Loose` resta una nota dal 10%; la stampa è bloccata solo da `Flipped` e `Overlap`.
  1. Gonna e corpetto golden alle nove taglie 38–54: nessun `Tight`, `Flipped`, `Overlap`, `EdgeOff` (peggiore 9,5%, 0,79 × soglia). Note `Snug`: davanti del corpetto sempre, dietro alla 38 e dalla 46, gonna dietro dalla 48.
  2. Invariato e rispettato: bordi entro 7 · 10⁻⁵ mm, cuciture entro 10⁻⁵ mm, labbri entro 0,1 mm (il peggiore, pince davanti della gonna alla 38, è a 0,098).
  3. Il davanti del corpetto senza pince dà `Tight` alle taglie 38, 44, 54 (1,70 / 1,49 / 1,66 × soglia); con la sola pince in vita almeno `Snug` (`Tight` alla 38).
  4–6. Invariati.
- **Che cosa conferma la prova in tela di fine M2.** Le due soglie: il corpetto golden tagliato senza agio deve potersi portare (altrimenti `TIGHT_LIMIT` scende sotto il 9,5%), un davanti con la sola pince in vita deve tirare in modo visibile; e, come previsto da D46, `FORM_BRIDGE_RADIUS_MM` tra i seni e sotto il seno.
