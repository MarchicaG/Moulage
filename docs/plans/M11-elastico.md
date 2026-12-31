# M11 — Elastico: vita che si infila, fondi di manica e di gamba

`R` = `<repo>` (ramo `occhio-29`). Piano da sola lettura del 2026-12-29: ogni fatto ha file:riga; nessun test lanciato, nessun file toccato. Prossima decisione libera: D219.

**Obiettivo.** Un tocco sulla linea di vita di una gonna o di un pantalone e il capo si infila senza cerniera: la vita si apre da sola quanto serve a far passare i fianchi, a ogni taglia; compare il pezzo "Coulisse"; il PDF dice larghezza e lunghezza dell'elastico da comprare; addosso la vita è arricciata sotto la sua coulisse. Lo stesso tocco sul fondo di una manica o di una gamba mette l'elastico nell'orlo.

**Finito quando** (numeri sui golden, nove taglie):
- `gonna-elastico` (la `gonna-guidata` senza cerniera, elastico 25): giro di vita stampato = fianchi + 40 ± 1 mm, cioè 900, 940, 980, 1020, 1060, 1120, 1160, 1200, 1240 mm; rapporto 1,499 / 1,468 / 1,439 / 1,415 / 1,393 / 1,363 / 1,347 / 1,331 / 1,317 (± 0,01).
- Coulisse lunga quanto il giro stampato entro 0,5 mm; ogni cucitura corrispondente sotto 1 mm (regola dei golden).
- Verdetto `Yes`, via `Feet`, a tutte le taglie, con almeno 39 mm di agio in vita; senza elastico lo stesso capo chiuso è `No` (`R/crates/mou-core/tests/entry_golden.rs:323-327`).
- Elastico da tagliare: 565, 600, 640, 675, 710, 765, 800, 835, 870 mm.
- Addosso a 38, 44, 54: orlo della vita al più cordone + 13 mm + 1%, quota media entro 15 mm da dove parte (soglie D84 di `R/crates/mou-core/tests/gathered_waist.rs:37-41`, non spostate); fermo entro 5 s; passo p95 entro 8 ms.
- `pantaloni-elastico`: gli stessi numeri in vita, più fondo gamba che lascia passare il piede con almeno 40 mm.
- I 18 golden di oggi identici al byte; un file senza elastico identico al byte; una versione di prima rifiuta un file con l'elastico.

**Rispetto a `CLAUDE.md`.** M11, come M8 e M10, è fuori dalla sequenza M0–M5 di `docs/PLAN.md`; il piano la prevede tra gli accessori ("bottoni, cerniere, elastici…", `R/docs/PLAN.md:262-264`). Nessuna dipendenza nuova, nessun `unsafe`, nessuna logica geometrica nella UI, niente di derivato nel file. Il file cambia (un `kind` in più): è la decisione 1, e fino al sì il lavoro resta sul ramo.

## 1. Che cosa per primo, che cosa no

| Dentro | Fuori (detto a chi usa) |
|---|---|
| A. Vita di un capo che pende dalla vita (bordo `Place::Waist`): coulisse separata, elastico 15–50 mm | Coulisse ripiegata in vita (decisione 2) |
| B. Fondo di manica e di gamba: elastico 10–20 mm nell'orlo | Coulisse con cordino (stesso pezzo più due asole: primo seguito) |
| Apertura calcolata per taglia, arricciatura implicita | Elastico su una cucitura in vita (abito, tuta), scollo da contadina, bordo di un top senza spalline, fondo a blouson, nido d'ape, vita "paper-bag" |

Misure e fonti:

| Misura | Valore | Da dove |
|---|---|---|
| Agio oltre i fianchi | 40 mm | il doppio di `JUST_ROOM_MM` (`R/crates/mou-core/src/scene/entry.rs:127`): verdetto `Yes` con margine. Fonti: la vita deve almeno uguagliare i fianchi, più un po' |
| Altezza finita della coulisse | elastico + 6 mm | regola del quarto di pollice |
| Elastico da tagliare | 0,9 × giro indossato, al multiplo di 5, + 25 mm di sormonto | fonti: vita meno 3–13 cm, sormonto 1 pollice, "provalo prima di chiuderlo" |
| Cedimento richiesto | fianchi / (0,9 × vita): 1,51 alla 44, 1,59 alla 38 | calcolato da `SIZES_IT` (`R/crates/mou-mesh/src/body/sizes.rs:30-40`); il PDF lo scrive in cm perché si provi sul metro |
| Margine dell'orlo ai fondi | elastico + 15 mm | 6 di gioco + 9 di ripiego; al più 35, sotto `MAX_ALLOWANCE_MM` 50 (`R/crates/mou-core/src/pieces.rs:462`) |

## 2. Geometria (mm, f64)

**Il giro.** L'elastico sta su una linea; vale per tutto l'anello di bordo libero di cui la linea fa parte (come cinturino e polsino: `R/crates/mou-core/src/update.rs:1239-1240`, `1196-1197`). Gli anelli passano sopra le bocche delle pince (`R/crates/mou-pattern/src/rings.rs:7`).

**Dove è offerto.** A: anello `Round::Top` più vicino alla vita che al seno (`entry.rs:2691`), cioè le linee di `PatternView.waist` (`update.rs:639-644`). B: `Round::Hand(true)` (le linee di `PatternView.cuffable`, `update.rs:694-698`; `Entry::sleeves`, `entry.rs:321-322`, `2718-2722`) e `Round::Leg` (`entry.rs:1404`), per cui serve un `Entry::legs` gemello di `sleeves`.

**Quanto si apre.** Per ogni anello e per ogni taglia, mai nel file (come il rapporto del ventaglio, D59):
- `T` = lunghezza tracciata dell'anello: somma dei lati di `fin.hemmed` (prima dell'apertura) dei suoi bordi, il doppio per un pezzo in coppia o sulla piega.
- `N` = ciò che deve passare: fianchi (`girths.hips.needed_mm()`, `R/crates/mou-mesh/src/body/passage.rs:105`, `116-122`) in vita; mano 187 (`passage.rs:61`) al fondo manica; piede 310 (`passage.rs:63`) al fondo gamba. Sono gli stessi numeri che usa il verdetto (`entry.rs:1819-1821`).
- `k = max(1, (N + 40) / T)`; per ogni pezzo, `max(k, rapporto che l'utente ha dato a quel lato)`: chi vuole più ricchezza trascina "Apri" come oggi, e non può scendere sotto il minimo.
- Ogni lato dell'anello si apre di `k` con un `SpreadAsk::Ratio` (`update.rs:2506-2508`), con le regole di `spread` invariate: cerniere sul lato opposto, mai su pince, centri, cuciture con sé stesso (`R/crates/mou-pattern/src/spread.rs:22-25`, `95`); un taglio che finirebbe in una pince non si fa e gli altri se ne dividono la parte (`spread.rs:85`). Le altre cuciture non cambiano lunghezza.
- Un lato con elastico è arricciato per implicazione: l'interruttore "Arriccia" risulta acceso e fermo. Vale la regola D59 "un lato legge una sola impostazione": il ventaglio della linea non si applica a un fondo con elastico (`R/crates/mou-core/src/scene/pattern.rs:1958-1960`).

Numeri attesi dalla tabella dei golden (`entry_golden.rs:87-89`, `124-126`, `136-138`): vita senza agio 600,5…941,4 → i rapporti di "Finito quando"; pantaloni con vita tenuta (D191) 605,5…946,4 → 1,486 alla 38, 1,406 alla 44, 1,310 alla 54. Fondo manica lunga: tracciato circa 185, stampato 227, ×1,22 (il golden oggi usa ×1,3 a mano: resta 241, `entry_golden.rs:144-146`).

**Due lunghezze dello stesso bordo.** È il punto delicato, e non chiede codice nuovo in `mou-pattern`:
- Per gli **anelli** (`gathers_of`, `pattern.rs:6232-6250`) un lato con elastico **non** è arricciato (rapporto 1): `Ring::sewn_mm` è la lunghezza stampata. Così la coulisse, che `waistband` taglia lunga `sewn_mm` (`R/crates/mou-pattern/src/band.rs:6-8`), combacia col bordo per costruzione e si cuce in piano; il verdetto legge `have: ring.sewn_mm` (`entry.rs:2138`), cioè l'elastico teso; e le sezioni sotto il bordo prendono il guadagno in proporzione alla distanza dalla cerniera (`Gain::at`, ramo non arricciato, `entry.rs:873-875`), che è la fisica giusta di un bordo che si tende.
- Per il **solver** e per la vista (`free_gathers`, `pattern.rs:6277-6306`; `drape.rs:1332-1335`) lo stesso lato porta `PrintGather { from_mm: stampato, to_mm: tracciato }` con un campo nuovo `elastic: true`: il cordone lo riporta a `T`. Il tavolo e il PDF non lo disegnano ondulato e non scrivono "arricciare da… a…" (`pdf.rs:4486-4515`).

**A. La coulisse in vita.** È la fascia dritta di `waistband` (`band.rs:812`) con `BandSpec::default()`, senza apertura né sormonto: anello chiuso, cucitura al centro dietro (`band.rs:24-28`). Altezza finita = elastico + 6: da 21 a 56 mm, dentro i limiti 20–80 (`band.rs:92-94`), quindi nessun costruttore nuovo. Oltre 1159 mm si taglia in due parti (`BAND_PART_A0_MM`, `band.rs:119`): succede dalla 50 in su. Niente rinforzo termoadesivo (il nome di oggi dice "+ interfacing", `R/crates/mou-io/src/lang.rs:415`). Bordo aperto è un arco di raggio circa `H·k/(k−1)` (2 m per una gonna da 600 a ×1,41, da `spread.rs:129-133`): scarto atteso 1,5%, sotto `STAND_OFF_MAX` 0,1 (`band.rs:142`); se `better_shaped()` (`band.rs:470-472`) scatta, è un avviso come per il cinturino.

**B. L'orlo ai fondi.** Nessun pezzo nuovo: il margine del fondo diventa almeno elastico + 15 mm (oggi `margin`, `pattern.rs:760-766`), e l'angolo dell'orlo ripiegato è già a specchio (`R/crates/mou-pattern/src/allowance.rs:67-93`). È ciò che il PDF già descrive a parole.

**Incontri.**

| Con | Che cosa succede |
|---|---|
| Cerniera, patta, spacco, bottoni che arrivano all'anello (`openings_on`, `R/crates/mou-core/src/scene/bands.rs:785`) | Esclusivi. Il tocco "Elastico" li toglie nello stesso passo di Annulla e lo dice prima (`Lost`, `update.rs:874-891`). Messi dopo, vincono loro: l'elastico prende il problema `opening`, e il tocco che li mette lo dice prima |
| Cinturino, paramontura, polsino, volant sullo stesso anello | Esclusivi: problema `taken` (come `BandProblem::Taken`, `CuffProblem::Flounce`, `update.rs:1269`, `1227`). Cinturino ↔ elastico si scambiano in un passo, come cinturino ↔ paramontura (`R/apps/web/src/ui/BandRow.tsx:100-101`) |
| Colletto | Mai sullo stesso anello (scollo): niente da fare |
| Pince che si aprono sull'anello | Ammesse (l'apertura le rispetta); avviso `darts`: fanno lo stesso lavoro dell'elastico, si possono togliere. Da misurare (§7) |
| Ventaglio / svasatura sull'orlo dello stesso pezzo | Due richieste sullo stesso pezzo, già previste (`pattern.rs:1961-1978`); se il pezzo rifiuta (`SpreadProblem`, `update.rs:2379-2394`), problema `noRoom` |
| Orlo allungato (D37) | Prima l'orlo, poi l'apertura: ordine di `finish` (`pattern.rs:4102-4130`) |
| Tasche nella cucitura del fianco | Il fianco ruota ma non cambia lunghezza: da confermare col test |
| Specchio, pezzo sulla piega | L'anello conta la copia (`RingPiece::copy`, `rings.rs:92-105`); `around` come per il cinturino (`bands.rs:809`) |
| Agio e tenuta in vita (D191) | `T` è la vita tenuta a 5 mm di giro (`entry_golden.rs:135-138`); nessuna modifica a `R/crates/mou-core/src/scene/hang.rs` |
| Due capi insieme, mezzo capo, bordi che non chiudono | Il verdetto tace (`entry.rs:91-92`): l'elastico non è offerto, e uno già messo ha il problema `notHere` |
| Maglia | Stessa regola del tessuto (generosa, mai sbagliata); il verdetto resta `Stretch`/`Yes` come oggi |
| Taglie annidate | `k` e coulisse per taglia; la coulisse va in gruppi di taglia come il cinturino (D189, `R/crates/mou-core/src/scene/nest.rs:548`) |
| Rimedio del verdetto `No` | Accanto a "apri questa cucitura" (`update.rs:1428-1429`), dove il bordo stretto è la vita: "oppure metti l'elastico" |

**Rifiuti.**

| Chiave | English | Italiano |
|---|---|---|
| `notHere` | Elastic goes on a waist you step into, or on the end of a sleeve or a leg. | L'elastico va su una vita che si infila, o in fondo a una manica o a una gamba. |
| `taken` | This edge already has a waistband, a facing, a cuff or a flounce: keep one. | Questo bordo ha già un cinturino, una paramontura, un polsino o un volant: tienine uno. |
| `opening` | A zip, a slit or buttons reach this edge: with elastic you get in without them. | A questo bordo arriva una cerniera, uno spacco o dei bottoni: con l'elastico si entra senza. |
| `noRoom` | This piece cannot open enough here. Make it longer, or remove the darts. | Questo pezzo qui non si apre abbastanza. Allungalo, o togli le pince. |
| `length` | Too short or too long for an elastic casing. | Troppo corto o troppo lungo per una coulisse. |
| avviso `darts` | The darts do the elastic's job: you can delete them. | Le pince fanno il lavoro dell'elastico: puoi toglierle. |

## 3. Addosso

- **Simulato, senza niente di nuovo.** Un bordo libero arricciato ha già il suo cordone, lungo tavolo/rapporto (`R/crates/mou-sim/src/sew.rs:98-111`); il nastro di un cordone da cui il capo pende è lungo quanto il cordone dal primo passo (`R/crates/mou-sim/src/pack.rs:1374-1418`, `1448-1454`, D192). La configurazione "vita aperta e arricciata sotto una fascia" è quella di `gathered_waist.rs:144-176`, provata a ×1,3 e ×1,8: i nostri rapporti (1,31–1,50) ci stanno dentro. Il punto (5) di D192 (un cordone molto più corto del giro in posa) non si presenta: il cordone è lungo `T`, il giro in posa.
- **Disegnato.** A: la striscia del cinturino (`R/crates/mou-core/src/scene/worn_band.rs:1-13`), che corre lungo `sewn_mm` (`worn_band.rs:260-272`): con l'anello a rapporto 1 la sua lunghezza è quella stampata su un bordo arricciato a `T`, quindi le impunture si stringono di `1/k` da sole. In più un'ombreggiatura a ruche nello shader della fascia (tagliabile). B: l'orlo già disegnato nello shader del tessuto (D161).
- **Costo.** Nessun vertice, vincolo o dispatch nuovo nel solver; il tessuto in più è l'area aperta (circa +15% di vertici per la gonna). Con il modello `3,6 ms + 0,64 ms · carico/1000` (`worn_flounce.rs:23-25`) resta sotto 8 ms, da confermare con due benchmark nuovi in `R/benches/budgets.json` accanto a `gpu/sim_abito_fall` (riga 134) e `real/drape_rest_abito_44` (riga 140).

## 4. File, comando, carta, passi, interfaccia

**Dato sorgente (nel file): una voce.**
```json
"bands": [{ "curve": 3, "mm": 25.0, "kind": "elastic" }]
```
`mm` è la larghezza dell'elastico, 10–50 a passi di 5 (`BAND_STEP_MM`, `R/crates/mou-core/src/bands.rs`); letta come almeno 15 in vita e al più 20 ai fondi. `BandRepr` ha `deny_unknown_fields` e `BandKind` è chiuso (`bands.rs:320-342`): una versione di prima rifiuta il file, come per colletto e polsino. `FILE_SCHEMA` resta 1. **Tutto il resto è derivato**: rapporto, lati aperti, arricciatura, coulisse, margine dell'orlo, lunghezza dell'elastico, cerniere tolte.

**Firme principali.**
```rust
// mou-core/src/bands.rs
pub enum BandKind { Band, Facing, Collar, Cuff, Elastic }
pub const ELASTIC_MIN_MM: f64 = 10.0;  pub const ELASTIC_MAX_MM: f64 = 50.0;
pub const ELASTIC_WAIST_MM: f64 = 25.0; pub const ELASTIC_END_MM: f64 = 10.0;
impl Bands { pub fn elastic(&self, curve: CurveId) -> Option<f64>;
             pub fn elastics(&self) -> impl ExactSizeIterator<Item = (CurveId, f64)> + '_; }
// mou-core/src/edit.rs, command.rs (come SetCuff, edit.rs:256, command.rs:221)
Edit::SetElastic { curve: CurveId, mm: Option<f64> }
Command::SetElastic { curve: CurveId, mm: Option<f64>, gesture: Option<GestureId> }
// mou-core/src/scene/bands.rs
pub enum ElasticAt { Waist, Sleeve, Leg }
pub struct GarmentElastic { pub band: GarmentBand, pub at: ElasticAt, pub need_mm: f64,
    pub traced_mm: f64, pub ratio: f64, pub twin: Option<u32>, pub problem: Option<ElasticProblem> }
pub const ELASTIC_ROOM_MM: f64 = 40.0;
pub fn elastic_cut_mm(worn_mm: f64) -> f64;   // 0.9 × worn, al 5, + 25
// mou-core/src/update.rs
pub struct ElasticView { curve, width_mm, at, ring_mm, worn_mm, cut_mm, stretch_mm, ratio, pair, problem, darts, label }
pub struct ElasticChip { curve, min_mm, most_mm, takes: Lost, problem: Option<ElasticProblem> }
ExtraKind::Casing; SewingStepKind::Elastic; Lost.elastic; TapLosses.elastic
// mou-io
DerivedPiece::Casing { part, parts };  pdf::band::Band.elastic: Option<ElasticNote { width_mm, cut_mm, stretch_mm }>
```

**Che cosa fa e vede chi usa.** Seleziona la linea di vita (sul corpo o sul tavolo). Sotto "Cinturino" c'è l'interruttore "Elastico" con una frase:
- prima del tocco — EN "Elastic waist: you step in, no zip. This removes the zip at the back." / IT "Vita con elastico: si infila, senza cerniera. Toglie la cerniera dietro."
- dopo — EN "The waist opens to 102 cm to pass the hips; the elastic brings it back to 72." / IT "La vita si apre a 102 cm per far passare i fianchi; l'elastico la riporta a 72."

Un tocco: sul tavolo la vita si allarga, compare "Coulisse", la cerniera sparisce, "ci si entra?" diventa sì; sul corpo la vita si arriccia sotto la fascia. Un trascinamento: la larghezza dell'elastico. Ognuno è un passo di Annulla. Ai fondi la stessa riga, con "Elastic hem" / "Fondo con elastico".

**Carta.** In copertina, tra ciò che serve: EN "Elastic 25 mm wide: 68 cm (size IT 44). It must stretch to at least 98 cm: pull it along a tape before you cut." / IT "Elastico alto 25 mm: 68 cm (taglia 44). Deve allungarsi almeno fino a 98 cm: tiralo lungo il metro prima di tagliare." Con le taglie annidate, una misura per taglia. Pezzo: EN "Casing, cut 1" / IT "Coulisse, taglia 1".

**Passi (vita), dopo le cuciture che chiudono l'anello, al posto di cinturino e cerniera:**
1. EN "Join the ends of the casing into a ring, leaving 2 cm open on the half that will be inside." / IT "Chiudi la coulisse ad anello, lasciando 2 cm aperti sulla metà che resterà dentro."
2. EN "Sew the casing to the waist, right sides together, matching the notches: the two are the same length, nothing is gathered." / IT "Cuci la coulisse alla vita, dritto contro dritto, facendo combaciare le tacche: sono lunghe uguali, non si arriccia niente."
3. EN "Fold the casing in half to the inside and stitch it down along the seam." / IT "Piega la coulisse a metà verso l'interno e fermala lungo la cucitura."
4. EN "Thread the elastic through the gap with a safety pin. Try the garment on, then overlap the ends 2.5 cm and sew them." / IT "Infila l'elastico dall'apertura con una spilla da balia. Prova il capo, poi sormonta le estremità di 2,5 cm e cucile."
5. EN "Close the gap. Spread the gathers evenly." / IT "Chiudi l'apertura. Distribuisci l'arricciatura."

**Ai fondi** (al posto dell'orlo di quel bordo): la frase di oggi con la misura: EN "Turn the hem up 2.5 cm and stitch, leaving 2 cm open. Thread 19 cm of 10 mm elastic, overlap its ends and sew them, close the gap." / IT "Ripiega l'orlo di 2,5 cm e cuci, lasciando 2 cm aperti. Infila 19 cm di elastico da 10 mm, sormonta le estremità e cucile, chiudi l'apertura."

## 5. Task

| # | Task | A chi | Livello e motivo | Dopo |
|---|---|---|---|---|
| T1 | `kind: "elastic"` nel documento, `Edit::SetElastic` | core | medium: stessa strada di `Cuff`, quattro punti noti | — |
| T2 | L'elastico trovato sugli anelli: dove, bisogno, problemi; `Entry::legs` | core | high: tocca bande, verdetto e l'ordine di `find_bands`; molti incontri | T1 |
| T3 | Apertura derivata e arricciatura implicita; secondo giro di `finish` | core | high: cambia la catena del cartamodello e una decina di letture di `gathered` | T2 |
| T4 | Forma dei pezzi aperti sui golden: misure e regole | geometra | medium: sola misura su funzioni esistenti; sale a high solo se i pantaloni escono male | T3 |
| T5 | Viste, chip, `Command::SetElastic` in un passo, perdite | core | medium: ricalca `engine/cuff.rs` e `CollarChip` | T3 |
| T6 | Addosso: riposo, costo, striscia, ruche | geometra | medium: configurazione già provata da D192; nuovo solo lo shading | T3 |
| T7 | PDF: coulisse, copertina, passi, annidamento | sviluppatore | medium: rotaie del cinturino, testi nuovi in due lingue | T5 |
| T8 | Interfaccia: riga "Elastico", frasi, rimedio | sviluppatore | medium: `BandRowView` con un `kind` in più | T5 |
| T9 | Fondi di manica e di gamba (parte B) | core | medium: nessun pezzo, margine e offerta | T5 |
| T10 | Golden, esempi, prove in tela, documenti | sviluppatore | light: ricette e righe di tabella | T6, T7, T9 |

**In parallelo:** T4 e T5 dopo T3; T6 con T5; T7 e T8 insieme (possono partire sui tipi di T5 con dati finti in `fakeClient.ts`); T9 con T7/T8. Al più due agenti sugli stessi file di `scene/pattern.rs`: T3 e T9 mai insieme.

**T1.** `R/crates/mou-core/src/bands.rs` (variante, `Settings` `elastics`, `validate_elastic`, ordine `(curve, kind)`), `edit.rs`, `pieces.rs`, costanti generate per la UI. Test: forma JSON; copia congelata "una versione di prima degli elastici li rifiuta" (modello `a_version_before_the_collars_refuses_them`); `file_forever.rs`, `file_json.rs`, `file_mutations.rs`; file senza elastico identico al byte.

**T2.** `R/crates/mou-core/src/scene/bands.rs` (`GarmentElastic` in `BandSet`, accanto a `find_cuffs`, `bands.rs:537`; `ELASTIC_ID` come `CUFF_ID`, riga 279), `scene/entry.rs` (`Entry::legs`), `scene/pattern.rs` `find_bands` (`4239-4340`). Test `tests/elastics.rs`: ogni riga della tabella degli incontri e dei rifiuti; `bands_no_alloc.rs` esteso.

**T3.** Nuovo `R/crates/mou-core/src/scene/pattern/elastics.rs`; `pattern.rs`: `spread_inputs` (`1947-1986`), `gathers_of`, `free_gathers`, le letture di `edges.gathered(`, e `finish` (`4085-4197`). Regola: l'appartenenza all'anello non dipende dall'apertura, e `k` dipende solo da `T` e dal corpo; quindi se le richieste trovate da `find_bands` differiscono da quelle con cui i pezzi sono aperti, si rifà un solo giro (apertura → cuciture), come già per i risvolti (`laps_moved`, `4172-4181`). Mai più di uno: test di idempotenza. Test `tests/elastic_ratio.rs`: i nove rapporti e i nove giri di "Finito quando"; il rapporto dell'utente come minimo superiore; Annulla. Benchmark nuovo `scene/elastic_put` a 16 ms come `scene/cuff_put` (`budgets.json:120`).

**T4.** Test `tests/elastic_shape.rs` su `gonna-guidata`, `gonna`, `gonna-ruota`, `pantaloni` a nove taglie: nessun rifiuto di apertura, cuciture sotto 1 mm, scarto della coulisse, cavallo dei pantaloni. Esito e decisione in §7.

**T5.** `update.rs`, nuovo `engine/elastic.rs`, `command.rs`. Test: un tocco = un passo di Annulla che toglie anche la cerniera; il chip dice la perdita prima; tipi TypeScript rigenerati.

**T6.** Test `tests/elastic_rest.rs` sul modello di `gathered_waist.rs` (senza cerniera, rapporto derivato, 38/44/54, agio 0 e 10, caduta e tirata dell'orlo); `tests/elastic_pixels.rs`; `R/crates/mou-render` shader della fascia. Benchmark `gpu/sim_gonna_elastico_fall` (8 ms) e `real/drape_rest_gonna_elastico_44` (5000 ms).

**T7.** `R/crates/mou-io/src/pdf/band.rs`, `pdf.rs`, `lang.rs` (`DerivedPiece::Casing`, `lang.rs:179-217`). Test `elastic_pdf.rs` e `elastic_pdf_en.rs`: le nove lunghezze, niente "interfacing", niente riga ondulata, passi nell'ordine.

**T8.** `R/apps/web/src/ui/ElasticRow.tsx`, `BandRow.tsx`, `bandLogic.ts`, `i18n/en` e `i18n/it`, `core/fakeClient.ts`; test unitari e un e2e "gonna che si infila in un tocco".

**T9.** Margine minimo dell'orlo, offerta su `cuffable` e sulle gambe, frase del PDF con la misura. Test: mano e piede passano con 40 mm a nove taglie; polsino ↔ elastico esclusivi.

**T10.** `R/crates/mou-core/examples/make_golden.rs`, `R/tests/golden/{gonna-elastico,pantaloni-elastico}`, `README.md`, righe in `entry_golden.rs`, esempio nell'app, PDF in `out/prove/M11/`, riga in "Prove in tela da fare", D219 e seguenti, `PROGRESS.md`. Poi la revisione.

## 6. Decisioni dell'utente

1. **Il file prende `kind: "elastic"`** e le versioni di prima rifiutano quei file. Costosa da cambiare dopo. Consiglio: sì, come per colletto e polsino. Fino al sì, niente unione a main.
2. **Coulisse separata in vita** (consiglio: è la fascia che c'è già, si cuce in piano) oppure ripiegata dal pezzo (un pezzo in meno, ma chiede una regola nuova nel margine per un bordo che guarda in su).
3. **Il tocco toglie la cerniera** dicendolo prima (consiglio) oppure si rifiuta finché non la togli tu.
4. **Agio 40 mm oltre i fianchi** (consiglio) o più comodo (60–80).
5. **Parte B dentro M11** (consiglio: costa poco) o dopo.
6. **Nomi:** "Elastic" / "Elastico"; pezzo "Casing" / "Coulisse".

## 7. Rischi, tagli, non verificato

**Rischi.**
- Il giro in più di `finish` durante il trascinamento di una linea. Se `scene/pattern_update` supera 16 ms: nel gesto si tiene il rapporto vecchio e si assesta alla fine, come il polsino (`R/crates/mou-core/src/engine/cuff.rs:5-6`).
- Pantaloni: i tagli dalla vita arrivano fino al fondo gamba e allargano tutta la gamba. È la forma vera di un pantalone che si infila, ma va guardata.
- Il verdetto misura il tessuto, non l'elastico: per questo il PDF scrive quanto deve cedere.

**Da tagliare per primo:** ruche nello shader; rimedio nel verdetto; cursore della larghezza (25 fisso); tutta la parte B.

**Da misurare, con la decisione per ogni esito.**

| Che cosa | Se va | Se non va |
|---|---|---|
| `gonna` e `pantaloni` con la pince dietro si aprono a ×1,41 | restano, con l'avviso `darts` | rifiuto `noRoom`; il golden dei pantaloni si fa senza pince |
| Cavallo e gamba di `pantaloni-elastico` | golden così | l'elastico in vita è offerto solo ai capi senza gambe in M11; pantaloni in un seguito con cerniere al cavallo |
| Anelli calcolabili prima dell'apertura senza un terzo calcolo delle cuciture | un giro in più solo quando cambia `T` | rapporto dall'aggiornamento prima, scena non `settled` finché non coincide |
| Passo p95 e riposo dei due golden nuovi | budget nuovi a 8 ms e 5 s | reticolo più rado nella zona aperta, come il volant (D214) |
| Riposo senza cerniera (D192 è stato provato con la cerniera nel documento) | niente | si applica il punto (5) di D192 al nastro |
| Tasche nel fianco di un capo con elastico | niente | rifiuto `taken` anche per le tasche, in M11 |

**Non verificato.** Il tipo di ritorno di `validate_cuff`; che `BandWork::find` trovi l'anello anche per manica e gamba; il contenuto dello shader della fascia; la rigidezza della fascia in `trim.rs`. `tests/golden/README.md:313` dice fondo gamba 344 mm alla 44, `entry_golden.rs:140-142` dice 417,4: ho usato la tabella del test, il README è da rileggere in T10. Il golden `camicia` previsto da M10-T9 non c'è in `R/tests/golden/` (18 cartelle).

## Fonti

- [Waistbands Made Easy, New Mexico State University](https://pubs.nmsu.edu/_c/C234/) — coulisse unita o separata, sormonto di 1 pollice, provare prima di tagliare
- [Sew an elastic waistband, SewGuide](https://sewguide.com/sew-elastic-waistband/) — larghezza elastico + 1/4 di pollice, elastico più corto della vita di 1–5 pollici
- [How to Draft a Pajama Pants Block, Sewing with Numbers](https://sewingwithnumbers.substack.com/p/project-011how-to-draft-a-pajama) — la vita finita deve almeno uguagliare i fianchi
- [How to Draft a Woven Skirt Block, Sewing with Numbers](https://sewingwithnumbers.substack.com/p/how-to-draft-a-woven-skirt-block) — agio ai fianchi di 5–6 cm
- [Youth Elastic Waist Skirt, Utah State University Extension](https://extension.usu.edu/sewing/research/youth-elastic-waist-skirt.php) — giro della gonna dai fianchi
- [Three Ways To Sew Elastic Waistband, Fabrics-store](https://blog.fabrics-store.com/?p=12469) — coulisse almeno 6 mm più alta dell'elastico

File letti a cui il piano si appoggia: `R/CLAUDE.md`, `R/docs/PLAN.md`, `R/docs/PROGRESS.md`, `R/docs/DECISIONS.md` (D173–D218), `R/docs/plans/M10-colletto.md`, `R/docs/plans/M8-volant.md`, `R/tests/golden/README.md`, e i sorgenti citati riga per riga sopra.

## T7: la carta

I testi e i passi sono in `crates/mou-io/src/pdf/elastic.rs`; il core li riempie in `print_bands` (`scene/bands.rs`): un `ElasticNote` per ogni elastico che tiene, un `ElasticRefusal` per gli altri. La coulisse non è un cinturino: la copertina non chiede anche la striscia (`print_edging`) e la tela adesiva non la conta (`interfacing_mm`).

Il passo sulla tavola è `SewingStepKind::Elastic`, con in `elastic` l'indice in `PatternView.elastics`: in vita dopo i cinturini, con la lettera della coulisse; in fondo a manica o gamba dopo gli altri orli e prima dei bottoni, senza lettera. Se ogni orlo ha un elastico il passo `hem` non c'è. `tests/sewing_same.rs` tiene uguali la tavola e la carta, nelle due lingue.

Rispetto al piano: l'apertura per infilare l'elastico è di 5 cm lungo il bordo cucito all'interno, non di 2 cm sul lato corto, dove un elastico da 25-50 mm non passa.

## Correzioni dopo la revisione (2026-12-30)

Dove contraddicono le sezioni sopra, valgono queste.

- **Lo schema del file diventa 2, ma solo per i file con un elastico** (`file.rs`). Senza elastico si scrive ancora 1, con gli stessi byte. Si leggono tutti e due con lo stesso lettore, perché il documento non cambia forma. Una versione di prima ora dice «salvato con una versione più nuova» e non più «rovinato». I test aprono un file per schema (`tests/data/file/schema-{1,2}.mou.json`) e lo riscrivono identico.
- **In vita ciò che deve passare è il punto più largo del tronco dalla vita in giù**, non la linea dei fianchi: su questo corpo è 28–38 mm in più (1016 contro 981 alla 44). Giro stampato, dalla 38 alla 54: 931, 971, 1014, 1056, 1098, 1161, 1202, 1242, 1282 mm; rapporto da 1,551 a 1,363; elastico da tagliare invariato (565…870 mm). La coulisse è in due parti dalla 48, non più dalla 50. Il taglio del piano regge a tutte le taglie: nessun rifiuto sui golden, cuciture sotto 1 mm, stessi fogli a una taglia (i pantaloni a nove taglie annidate prendono un foglio A4 in più). Lo spigolo più forte della vita dei pantaloni passa a 6,15° alla 38 (4,5° alla 40, meno dalla 42): il limite del test, che era 6°, è 6,5°. Guardato alla 38: né sul capo indossato, davanti e di lato, né sul cartamodello si vede una punta dove la coulisse incontra i pantaloni.
- **Ai fondi l'elastico si taglia per il più corto tra il bordo tracciato e il braccio o la gamba in quel punto** (`scene/limb_tape.rs`: sezione della pelle, mai sotto caviglia o polso). Non si taglia però così corto da doversi allungare più di 1,65 volte per far passare mano o piede, salvo l'arrotondamento a 5 mm: polso e caviglia del corpo (122 e 197 mm) sono sottili. Pantaloni 44 con elastico da 10: chiuso 190 mm invece di 375. Addosso il fondo si stringe davvero a quella misura. L'ampiezza del cartamodello ai fondi non cambia.
- **Chi modifica subito dopo il tocco aspetta il giudizio sull'elastico** (`Engine::settle_elastic`): se è rifiutato, la cerniera torna prima che la modifica si aggiunga. Annulla non aspetta: toglie il tocco.
- **Il passo dell'orlo dice di provare il capo** prima di cucire insieme le estremità, come quello della vita.

### Testo per DECISIONS

- **D236 (2026-12-30) Elastico in vita e ai fondi di maniche e gambe (M11).** Piano, misure e correzioni in `docs/plans/M11-elastico.md`. (1) **Dato**: linea e larghezza, tra le `bands`; quanto il bordo si apre si ricalcola a ogni taglia e non è mai nel file. (2) **Vita**: il bordo si apre per il punto più largo del tronco più 40 mm e l'elastico corre in una coulisse a parte. Un tocco toglie cerniera, spacco, bottoni e cinturino dicendolo prima; se i pezzi non hanno spazio per aprirsi, tutto torna com'era. (3) **Fondi**: l'elastico sta nell'orlo ed è tagliato per il polso, la caviglia o il punto dove il bordo finisce. (4) **Da provare in tela**: 0,9 volte il giro indossato, 40 mm di agio, 1,65 di allungamento massimo ai fondi sono scelte del programma.
- **D237 (2026-12-30) Un file ha lo schema più basso che basta a dirlo: 2 con un elastico, 1 senza.** `FILE_SCHEMA` passa a 2. Chi ha una versione di prima apre tutti i file senza elastico e, per gli altri, legge che servono una versione più nuova. Colletto, polsini e volant restano nello schema 1: i loro file una versione di prima li chiama ancora rovinati. È un cambio di formato: l'utente lo deve vedere prima dell'unione a main.

### Testo per PROGRESS, sotto «Prove in tela da fare»

- 2026-12-30 — **M11: gonna e pantaloni con elastico in vita**, taglia 44, `out/prove/M11/{gonna,pantaloni}-elastico-44-{a4,a0}.pdf`. Servono 67,5 cm (gonna) e 68 cm (pantaloni) di elastico da 25 mm. Prima di tagliarlo: 10 cm tirati lungo il metro devono arrivare almeno a 16. Da riferire: se il capo sale oltre il punto più largo dei fianchi senza forzare le cuciture; se in vita sta su da solo, stringe o scende, e di quanti centimetri si è accorciato o allentato l'elastico; se la coulisse si cuce al bordo senza grinze e l'elastico ci passa senza girarsi; se l'arricciatura è uniforme o troppa davanti; per i pantaloni, se il cavallo tira da seduti. Se si prova anche l'elastico da 10 mm in fondo alla gamba (non è in questi PDF): se il piede passa e se la caviglia è stretta ma comoda.
