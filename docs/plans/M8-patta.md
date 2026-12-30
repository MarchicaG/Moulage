# Patta dei pantaloni: piano (dopo D199)

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Letti: `docs/plans/M8-{bottoni,tasche,paramontura}.md`, D199, `crates/mou-core/src/{closures.rs,engine/zip.rs,scene/closures.rs,scene/laps.rs,scene/bands.rs,scene/pattern.rs}`. Sola lettura; nessuna richiesta contraddice `CLAUDE.md`.

## Decisioni per l'utente
1. **Finta staccata, non tutt'uno.** Il bordo cucito della finta è la copia del centro, come il sacco tasca (D195), quindi il contorno del davanti e la curva del cavallo non cambiano: è il difetto di `61c6fa71` evitato alla radice. Consiglio: staccata.
2. **Sui pantaloni «Metti la cerniera» al centro davanti fa già la patta.** Stesso gesto di oggi, risultato giusto; un interruttore «Coperta dalla patta» la riporta a cerniera semplice. Consiglio: sì.
3. **Lato sopra: destro di chi indossa, come i bottoni (D199).** Una regola sola nel prodotto; i jeans da uomo sono al contrario. Consiglio: destro; si cambia dopo senza toccare il file.

Il formato (`kind:"fly"`) resta sul branch fino al suo sì a `main`.

## Per chi non sa cucire
- Tocca il centro davanti dei pantaloni, o il rimedio «Metti la cerniera»: compaiono cerniera, due pezzi nuovi (finta e controfinta), la linea dell'impuntura sul davanti e il cinturino che copre la controfinta. Un Annulla toglie tutto.
- La lunghezza si trascina come quella della cerniera: 10–20 cm, parte da 16.
- Dove la patta non regge resta la cerniera semplice, con la frase del motivo. Mai un pezzo sbagliato.
- La patta coi bottoni non ora: chiede finta doppia con asole e altri passi. Non costa poco.

## Pezzi e margini (L = apertura, 160 mm)
- **Davanti**: contorno invariato. Margine sul centro 15 mm lungo l'apertura e 20 mm oltre (regola della cerniera, `CLOSURE_ALLOWANCE_MM`). Cerchietto «fine cerniera» come oggi, almeno 20 mm sopra dove il centro gira sotto il cavallo, e solo dove il centro sta entro 3 mm dalla sua corda.
- **Impuntura a J**, disegnata sul davanti: a 30 mm dal centro, raccordo di raggio 30, torna al centro 10 mm sotto il cerchietto. Scritta «solo sul davanti destro».
- **Finta**: una, più tela adesiva. Larga 40 mm, lunga L + 25, fondo tondo. Margini: 15 sul bordo cucito (bordi tagliati coincidenti col davanti), quello della vita in alto, 0 sul bordo curvo (zigzag).
- **Controfinta**: una, rettangolo piegato in due per il lungo. Finita 40 × (L + 35); da tagliare 100 × (L + 55). I margini dei lati lunghi sono quello del centro meno 5 (10 di partenza): il bordo con lo zigzag va a filo del bordo tagliato del davanti sinistro piegato, a 5 − 10 = −5 mm dal centro, e la piega arriva a −5 + 50 = 45, dove finisce il cinturino. Con un margine di 20: −10 + 55 = 45.
- **Lato sotto** (sinistro): del margine si piega tutto meno 5 mm (10 su 15), quindi sporge 5 mm oltre il centro; lì vanno nastro e controfinta.
- **Cinturino**: capo sopra a filo del centro; capo sotto oltre il centro di 45 mm (5 + 40) invece di 30. Bottone da 15 mm e asola da 18 dove sono già.
- **Da comprare**: cerniera da L, 1 bottone.

## Verso della finta (l'errore di D194 (9))
- La finta è un pezzo solo, tagliato una volta, e non è simmetrica. Cucita dritto contro dritto al davanti destro e rivoltata, a dritto in su ha la forma della striscia del davanti **sinistro**.
- Si disegna quindi come specchio sul centro della striscia del lato sopra. Sul pezzo: «tagliare 1, carta a faccia in su sul dritto della tela».
- Prova dedicata: la finta specchiata sul centro coincide con la striscia del davanti destro entro 0,01 mm, e il bordo cucito è lungo come il tratto.
- La controfinta è un rettangolo: nessun verso.

## Ordine di cucito
Il passo `fly` sta dove oggi sta la cerniera (`zip_after`): dopo il cavallo, prima del cinturino.
1. Tela adesiva sulla finta, zigzag sul bordo curvo; controfinta piegata, zigzag sui bordi aperti.
2. Cavallo davanti: dal cerchietto in giù.
3. Finta sul davanti destro, dritto contro dritto, dalla vita al cerchietto, a 1,5 cm; stira in fuori, sottopunto.
4. Davanti sinistro: piega il margine meno 5 mm (1 cm su 1,5); cerniera chiusa sotto la piega, controfinta sotto; cuci a filo della piega.
5. Sovrapponi centro su centro; dall'interno cuci l'altro nastro solo alla finta.
6. Dal dritto, impuntura a J sulla linea, controfinta tenuta da parte; travetta in fondo, che prende anche lei.
7. Poi cinturino, asola, bottone.

## Formato
- Voce di `edges.closures`: `{curve: <centro davanti>, from:"start", mm:160.0, kind:"fly"}`, nella stessa lista delle cerniere: una linea ha `zip` o `fly`.
- Per chi legge le cerniere è una cerniera: apertura, fermi, «ci si entra?», partenza del cinturino, rigidezza. Solo `scene/fly.rs` legge `kind`.
- File di oggi uguali al byte; i pantaloni salvati con `zip` restano con la cerniera semplice. Una versione vecchia non conosce la variante e rifiuta il file.

## Incontri
- **Cinturino**: `overlap_mm = 45` se parte da una patta (il campo è già variabile dopo i bottoni). Senza cinturino, con paramontura in vita: finisce ai due lati come oggi con la cerniera, e la copertina consiglia un gancetto.
- **Bottoni al centro (D199)**: sui pantaloni restano rifiutati (`crotch`). La patta è la loro strada.
- **Tasche (D195)**: la patta è al centro, quindi tasche su tutti e due i fianchi; il rimedio non mette più la cerniera al fianco.
- **Tuta e centri che non partono dalla vita**: `notWaist`, resta la cerniera semplice. Una gonna con il centro davanti cucito la prende senza codice in più: una prova sola.
- **Taglie**: L è fisso in mm (D162). Finta e controfinta hanno la lunghezza chiesta a tutte le taglie, anche dove il fermo si sposta, così l'annidato non si rompe; la finta si annida sul punto in alto, la controfinta è uguale per tutte. Patta rifiutata a una taglia sola: `structure`.
- **Addosso**: non si simula. I denti non si disegnano più (sono coperti), si disegna l'impuntura a J come striscia sul telo (binari di `worn_buttons.rs`); il bottone del cinturino c'è già.

## Interfacce (T1 le mette vuote)
```rust
// crates/mou-core/src/closures.rs, command.rs
ClosureKind::Fly;   Command::SetFly { curve: CurveId, on: bool, gesture: GestureId }   // SetZip su un centro che gira sotto il cavallo scrive Fly
// crates/mou-pattern/src/fly.rs   (T2)
pub const FLY_WIDTH_MM: f64 = 40.0; pub const FLY_BELOW_MM: f64 = 25.0; pub const FLY_SHIELD_MM: f64 = 40.0; pub const FLY_UNDER_MM: f64 = 5.0; pub const FLY_STITCH_MM: f64 = 30.0; pub const FLY_BENT_MM: f64 = 3.0;
pub struct FlyInput<'a> { pub outline: &'a PatternPiece, pub edge: u32, pub open_mm: [f64; 2], pub top_first: bool, pub over_is_copy: bool }
pub fn fly_facing(i: &FlyInput<'_>, ws: &mut FlyWorkspace, out: &mut PatternPiece) -> Result<(), FlyError>;   // edge 0 = bordo cucito; FlyError { Curved, Short, Shape }
pub fn fly_shield(open_mm: f64, out: &mut PatternPiece) -> [DVec2; 2];   // la piega
pub fn fly_stitch(i: &FlyInput<'_>, out: &mut Vec<DVec2>);   pub fn straight_run_mm(outline: &PatternPiece, edge: u32, top_first: bool, tol_mm: f64) -> f64;
// crates/mou-core/src/scene/fly.rs   (T3)
pub struct GarmentFly { pub closure: u32, pub piece: u32, pub edge: u32, pub over_is_copy: bool, pub stitch: Vec<DVec2>, pub problem: Option<FlyProblem>, pub label: u32 }
impl FlySet { pub fn flies(&self) -> &[GarmentFly]; pub fn parts(&self) -> &[FlyCut]; }   PatternScene::flies();   pub(crate) fn print_flies(set: &FlySet) -> mou_io::pdf::Flies;
// crates/mou-core/src/update.rs   (campi assenti se vuoti)
PatternView { flies: Vec<FlyView { closure, piece, stitch: Span, problem: Option<FlyProblem>, label }> }   pub enum FlyProblem { NotWaist, Curved, Short, Shape }
ExtraKind::{FlyFacing, FlyShield}   SewingStepKind::Fly   ClosureChip.fly: Option<bool>
// crates/mou-io/src/pdf/fly.rs   (tipi T1, corpo T4): elenco = capo, paramonture, sacchi, finta, controfinta, cinturini
```

## Task
**T1. Dato e impalcatura** — `core`.
- File: `crates/mou-core/src/{closures.rs,command.rs,edit.rs,update.rs,engine/zip.rs}`, scheletri di `scene/fly.rs` e `crates/mou-io/src/pdf/fly.rs`, typegen.
- Accettazione: file di oggi uguali al byte; una copia congelata del `ClosureKind` di oggi rifiuta `fly`; `zip` e `fly` sulla stessa linea rifiutati; Annulla ridà gli stessi byte; `Entry`, fermi e partenza del cinturino identici tra `zip` e `fly`.

**T2. Finta, controfinta, impuntura** — `geometra`. Parte con T1.
- File: `crates/mou-pattern/src/fly.rs` (nuovo), riga in `lib.rs`, `crates/mou-pattern/tests/fly_props.rs`, benchmark `pattern/fly`.
- Accettazione: bordo cucito lungo come il tratto entro 0,01 mm; la prova del verso sopra, nei due casi di `over_is_copy`; contorni semplici (`orient2d`); impuntura tutta dentro la finta di almeno 5 mm; `straight_run_mm` misurato su `pantaloni` 38–54, con i numeri nelle note; zero allocazioni; ≤ 20 µs.

**T3. Scena: tavolo, margini, cinturino, annidato, passi** — `core`. Dopo T1.
- File: `crates/mou-core/src/scene/{fly.rs,pattern.rs,pattern/laps.rs (solo lettura del lato sopra),bands.rs,nest.rs}`; test `crates/mou-core/tests/{fly.rs,fly_side.rs,fly_band.rs,fly_nest.rs,fly_no_alloc.rs}`.
- Accettazione (`pantaloni` × 9 taglie): finta e controfinta negli `extras`, in fogli e tela; cinturino lungo `giro + 45` con il capo sopra sul centro; bordi tagliati di finta e davanti coincidenti; tuta `notWaist` con la cerniera che resta; con tasche sui due fianchi e cinturino la stampa non ha avvisi; annidato 38–54 verde; senza patta vista e PDF uguali al byte; a riposo zero blocchi; `scene/pattern_update` entro 16 ms.

**T4. PDF** — `sviluppatore`. Dopo T1.
- File: `crates/mou-io/src/pdf/fly.rs`, `crates/mou-io/src/pdf.rs`; test `crates/mou-core/tests/fly_pdf.rs`.
- Accettazione: le scritte dei pezzi come sopra; linea a J sul davanti; in copertina «cerniera da 16 cm, 1 bottone da 15 mm» e i sette passi al posto del passo della cerniera; per gruppi di taglie se il fermo si sposta; con `Flies::NONE` byte uguali; `MOU_FLY_OUT` scrive in `out/prove/M8/patta/`.

**T5. UI, esempio, golden** — `sviluppatore`. Dopo T1.
- File: `apps/web/src/ui/{ZipRow.tsx,zipLogic.ts,ExtraPiece.tsx,PatternPiece.tsx}`, nuovi `ui/{flyLogic.ts,fly.test.ts}`, `strings.ts`, `core/{fakeClient.ts,examples.ts}`, `e2e/fly.spec.ts`, golden nuovo `pantaloni-patta`.
- Accettazione: sul centro dei pantaloni un tocco dà patta, due pezzi e linea a J al primo aggiornamento; «Coperta dalla patta» spenta lascia la cerniera; un Annulla per gesto; una frase per ognuna delle 4 chiavi; golden con cuciture sotto 1 mm.

**T6. Addosso** — `core`. Dopo T3.
- File: `crates/mou-core/src/scene/{worn_zip.rs,worn_buttons.rs,drape.rs}`; test `fly_pixels.rs`.
- Accettazione: con `fly` nessun dente disegnato e la J sul solo lato destro; passare da `zip` a `fly` non fa ricadere il capo; `gpu/main` nel budget.

## Che cosa tagliare per primo
1. La J addosso (T6): restano i denti nascosti.
2. La gonna con patta: solo pantaloni.
3. L'interruttore per tornare alla cerniera semplice: si toglie e si rimette la cerniera.

Non si tagliano mai: verso della finta, margine di 15 mm, cinturino che copre la controfinta, rifiuto della versione vecchia.

## Non verificato
- Quanto è dritto oggi il centro dei pantaloni nei primi 160 mm: lo misura T2; se supera 3 mm l'apertura si accorcia con la nota `moved`.
- Se la disposizione sulla tela può capovolgere un pezzo tagliato una volta sola (`FabricPlacement::flipped`): per la finta non deve.
- Dove sta in `pattern/laps.rs` la regola «destro di chi indossa», da riusare tale e quale.

## Stato di T2 (`crates/mou-pattern/src/fly.rs`)
Fatto e verde: `fly_facing`, `fly_shield`, `fly_stitch`, `straight_run_mm`, proptest, zero allocazioni. Il benchmark `pattern/fly` (budget 0,02 ms, pantaloni 54) è scritto e compila, ma **non è misurato**: il Mac era carico. Provati solo i test della patta e del sacco tasca; non la suite intera del crate né del workspace.

**Il verso: il ragionamento del piano è giusto.** Rifatto passo per passo in testa a `fly.rs`. La prova (`tests/fly_props.rs`, `sew`) cuce davvero: il davanti che sta sopra a dritto in su, la finta girata a faccia in giù e poi solo spostata e ruotata; ogni punto deve cadere sul davanti e il bordo cucito sul centro entro 0,01 mm. Provato con il centro che scende e che sale nel contorno, nei due casi di `over_is_copy`, sui pantaloni 38–54 e su 2000 davanti a caso. La finta del caso sbagliato esce dal davanti di oltre 36 mm: la prova sa fallire.
- `over_is_copy: true` è il caso dell'app con lo Specchio: si traccia il lato sinistro di chi indossa (`x > 0`) e sta sopra il destro. La finta è allora la striscia del contorno **così com'è, non specchiata**.
- `over_is_copy: false`: sta sopra il contorno dato, e la finta è la sua immagine speculare.

**Quanto è dritto il centro davanti di `pantaloni`** (`straight_run_mm` dalla vita, mm; scarto = distanza massima dalla corda). Si ristampa con `cargo test -p mou-pattern --test fly_props -- --ignored --nocapture`.

| Taglia | Inclinazione | Centro | Dritto a 1 mm | a 2 mm | a 3 mm | Scarto su 100 | su 160 | su 200 |
|---|---|---|---|---|---|---|---|---|
| 38 | 15,1° | 352 | 68 | 126 | 223 | 1,70 | 2,34 | 2,71 |
| 40 | 13,8° | 351 | 73 | 202 | 239 | 1,49 | 1,73 | 1,98 |
| 42 | 13,5° | 353 | 73 | 229 | 243 | 1,26 | 1,11 | 1,17 |
| 44 | 13,9° | 356 | 72 | 230 | 241 | 1,24 | 1,06 | 1,29 |
| 46 | 14,6° | 360 | 67 | 173 | 244 | 1,30 | 1,57 | 2,16 |
| 48 | 15,7° | 366 | 61 | 155 | 169 | 1,42 | 2,41 | 3,70 |
| 50 | 15,7° | 370 | 60 | 152 | 164 | 1,48 | 2,69 | 4,15 |
| 52 | 15,3° | 374 | 63 | 152 | 163 | 1,51 | 2,76 | 4,24 |
| 54 | 14,8° | 378 | 63 | 151 | 162 | 1,53 | 2,82 | 4,34 |

I 160 mm di partenza vanno bene a tutte le taglie, ma alla 54 con 2 mm di riserva. Oltre 162 mm la 54 non la prende più, oltre 169 nemmeno la 48: il campo 10–20 cm del piano vale per intero solo dalla 38 alla 46.

**Diverso dal piano**
- «Il bordo cucito è la copia del centro, come il sacco tasca» non vale: il sacco sta oltre la cucitura e tiene la curva del pezzo; la finta si ripiega sotto il davanti, quindi la sua curva segue la striscia ed è specchiata quando lo è lei. La lunghezza è la stessa entro 0,01 mm.
- Lo specchio è verticale, per il capo alto del centro, e non sul centro. Il centro è inclinato di 13–16°: specchiando su di lui il drittofilo della finta girerebbe del doppio, circa 30°. Le due immagini sono uguali a meno di una rotazione.
- In alto la finta non è squadrata: segue la vita del davanti punto per punto, così il cinturino prende tutti e due.
- Quattro bordi: 0 cucito, 2 libero (`FLY_FREE_EDGE`); vita e tratto di 25 mm sotto l'apertura sono 1 e 3, quale dei due lo dice `waist_edge`. `sewn_from_top` dice da che capo parte il bordo 0.
- `open_mm` si misura **dal capo alto del bordo**, come in `PocketInput`, e parte da 0; altrimenti `Shape`.
- Angolo in basso di raggio 35. `Shape` anche se nella striscia si apre una pince o se il davanti è più stretto della finta.
- `pocket.rs`: otto funzioni di servizio sono diventate `pub(crate)`, senza altre modifiche.

**Per T3 e T4**
- `ClosureEdge::open_mm` parte dal primo punto dell'edge: va girato come fa `stretch` in `scene/pockets.rs`.
- Prima di `fly_facing` accorciare l'apertura a `straight_run_mm(.., FLY_BENT_MM)`, con la nota `moved`. L è fisso per tutte le taglie: nell'annidato conta la taglia meno dritta.
- Margini della finta: 15 sui bordi 0 e di sotto, quello della vita sul bordo vita, 0 sul bordo 2. Sotto l'apertura il davanti ha 20: lì i bordi tagliati non coincidono e non devono, la finta non è cucita.
- `fly_stitch` è nel sistema del davanti e va chiamata dopo una `fly_facing` riuscita; se non c'è linea lascia vuoto.
- Tela adesiva: si taglia con la carta a faccia in su e la **colla in su**, altrimenti esce rovesciata: la colla va contro il rovescio della finta, che a dritto in su guarda in giù.
- Tela (`fabric_need`): letto il codice, un pezzo senza piega tagliato una volta non è mai `flipped`. Ma nel tratto piegato un taglio dà due pezzi speculari: va tenuto quello che a dritto in su è uguale alla carta. Da scrivere sul pezzo.
