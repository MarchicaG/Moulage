# Tasche nel fianco: piano di lavoro (M8 §2 punto 7)

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

R = la radice del repository. Letti: `R/crates/mou-core/src/bands.rs`, `scene/facings.rs`, `scene/closures.rs` e `closures/slits.rs`, `engine/slit.rs`, `R/crates/mou-io/src/pdf/facing.rs`, `R/apps/web/src/ui/FacingRow.tsx`, D194. Nessuna richiesta contraddice `R/CLAUDE.md`.

## Bottoni o colletto prima? No
Darebbero di più da vedere, perché aprono camicie e giacche; la tasca si vede solo su tavolo e PDF. Ma in 90 minuti verrebbero a metà. I bottoni chiedono la sormonta, cioè spostare il bordo del centro dei pezzi del capo (contorni, golden, capo addosso sovrapposto). Il colletto è un pezzo curvo a due strati che vale solo se si disegna addosso. La tasca non tocca né i contorni né il capo addosso e riusa spacco, paramontura ed `extras`. Dopo: bottoni (la paramontura c'è già), poi colletto.

## Obiettivo e criterio
Un tocco sulla cucitura di fianco mette la tasca: il sacco compare sul tavolo, il tratto è segnato sui due pezzi, il PDF ha sacco, lettera, cerchietti, copie e passi. Chiusa quando, su gonna, pantaloni, abito e tuta alle nove taglie, il bordo cucito del sacco è lungo come il tratto del capo entro 0,01 mm, senza tasche vista, PDF e file sono uguali al byte, e `check.mjs` è verde (resta il solo rosso voluto di `file_forever`).

## Scelte
1. **Dato**: voce `{curve, from, mm, kind:"pocket"}` in `edges.closures`, terza lista dentro `Closures`, come gli spacchi (D183): chi legge cerniere e spacchi non la vede. I file di oggi non cambiano; una versione vecchia non conosce la variante `pocket` di `ClosureKind` e rifiuta il file. `FILE_SCHEMA` resta 1.
2. **Dove si offre**: solo su una catena di cuciture `Join` tra due pezzi diversi che scende (`fall ≥ 0,8`), attraversa l'altezza dei fianchi e lì sta entro 35° dal fianco del corpo. Princesse, interno gamba e fianco del corpetto non hanno l'interruttore. Lo decide il core (chip), non la UI.
3. **Misure fisse**: il tratto cucito al sacco parte 70 mm sotto la vita del corpo, o sotto il capo alto della catena se parte più in basso; è lungo 190 mm, con l'apertura per la mano di 150 al centro. Sacco 150 × 270 mm. Nessun cursore.
4. **Forma sola**: il bordo cucito del sacco è la copia del tratto di cucitura del pezzo di `Seam::sides[0]`; il resto è una sagoma fissa. Lo stesso sacco va sull'altro pezzo, e la differenza è quella della cucitura stessa (sotto 1 mm, golden).
5. **Verso**: il sacco è disegnato come prolungamento del pezzo fuori dalla cucitura, quindi con lo stesso dritto: non si specchia mai nel codice. Si taglia sempre in coppia («tagliare 2, uno specchiato»), così i due versi ci sono anche per un capo tagliato una volta sola.
6. **Lati**: due dove la cucitura c'è due volte, uno a Specchio spento. Un lato sinistro con cerniera (scelta o trovata, D116) o spacco sulla stessa catena non ha tasca: «solo a destra». Se la cucitura c'è una volta sola e ha cerniera o spacco, il rifiuto è `zip` o `slit`.
7. **Pezzi**: un sacco per lato («Sacco tasca sinistra», «…destra»), ognuno in coppia. Due pezzi uguali costano un foglio in più, ma tela, elenchi e annidato contano giusto senza casi speciali.
8. **Orlo**: dal tratto all'orlo finito servono 300 mm (270 di sacco più 30); altrimenti `short`.
9. **Vita**: il tratto parte a `max(70, paramontura + 10)`. Il cinturino sta sopra la cucitura di vita, quindi nessun conflitto; il sacco pende dal fianco e non entra nella vita.
10. **Margine**: lungo il tratto e 20 mm oltre, il capo ha almeno 15 mm (`Wide`, come la cerniera), solo finché c'è la tasca. Il sacco ha lo stesso margine sul bordo cucito e si cuce a 1 cm dal bordo, così la cucitura della tasca resta 5 mm dentro il margine e non si vede. Curva del sacco: 10 mm.
11. **Segni**: la lettera, dopo quelle di cuciture, cinturini e paramonture, sul tratto dei due pezzi e sul sacco; tacche ai capi del tratto; cerchietti «apertura» ai capi dei 150 mm, con due tacche sul bordo cucito del sacco che vi combaciano, dove la cucitura di fianco gira attorno al sacco.
12. **Passi**: il passo `pocket` viene prima della sua cucitura. Cuci un sacco al davanti e uno al dietro a 1 cm; stira in fuori e fai il sottopunto; nella cucitura di fianco scendi fino al cerchietto, gira attorno al sacco e riprendi dal secondo; intacca il margine dietro e stira verso il davanti.
13. **Taglie e annidato**: i sacchi passano come pezzi normali, allineati sul primo punto del bordo cucito. Se lati o presenza cambiano tra le taglie, vale il rifiuto `structure`, come per la paramontura.
14. **Addosso**: non si simula e non si disegna; la cucitura resta chiusa, il capo non ricade, «ci si entra?» non la legge. La UI dice: «Sta dentro il capo: addosso non si vede.»

## Interfacce (T1 le mette vuote nel primo commit)
```rust
// R/crates/mou-core/src/closures.rs, edit.rs, command.rs
ClosureKind::Pocket;  pub struct Pocket { pub from: ClosureFrom /* capo alto */, pub mm: f64 /* 120..=200, la UI manda 150 */ }
impl Closures { pub fn pocket(&self, c: CurveId) -> Option<Pocket>; pub fn pockets(&self) -> impl ExactSizeIterator<Item = (CurveId, Pocket)> + '_; pub(crate) fn set_pocket(&mut self, c: CurveId, p: Option<Pocket>) -> Option<Pocket>; }
Edit::SetPocket { curve: CurveId, pocket: Option<Pocket> }   Command::SetPocket { curve: CurveId, on: bool, gesture: GestureId }
// R/crates/mou-pattern/src/pocket.rs   (T2; edge 0 = bordo cucito, dal capo alto; edge 1 = sacco)
pub const POCKET_TOP_MM: f64 = 70.0; pub const POCKET_PAST_MM: f64 = 20.0; pub const POCKET_WIDTH_MM: f64 = 150.0; pub const POCKET_DEPTH_MM: f64 = 270.0; pub const POCKET_MARGIN_MIN_MM: f64 = 15.0;
pub struct PocketInput<'a> { pub outline: &'a PatternPiece, pub edge: u32, pub span_mm: [f64; 2], pub top_first: bool }
pub fn pocket_bag(i: &PocketInput<'_>, ws: &mut PocketWorkspace, out: &mut PatternPiece) -> Result<(), PocketError>;   // PocketError { Short, Shape }
// R/crates/mou-core/src/scene/closures/pockets.rs   (T3)
pub struct SeamPocket { pub curve: CurveId, pub asked: Pocket, pub problem: Option<PocketProblem>, pub seam: u32, pub sides: PocketSides, pub span: [f64; 2], pub open: [f64; 2], pub seam_mm: f64 }
pub struct PocketSet { pub pockets: Vec<SeamPocket>, pub edges: Vec<ClosureEdge> /* open_mm = tratto */, pub marks: Vec<ClosureMark> /* capi dell'apertura */ }
pub struct PocketBody { pub waist_y: f64, pub hips_y: f64 }
pub fn resolve_pockets<'a>(doc: &Closures, table: &SeamTable, mirror: bool, piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>, body: &PocketBody, taken: [&ClosureSet; 2], found: &[Opening], facing_mm: f64, ws: &mut ClosureWork, out: &mut PocketSet);
// R/crates/mou-core/src/scene/pattern/pockets.rs   (T1; T4 aggiunge margini, tagli e vista)
PatternScene::find_pockets(input)   PatternScene::first_pocket(curve, body, cutting) -> Option<SeamPocket> /* None: niente interruttore */
// R/crates/mou-core/src/scene/pockets.rs   (T4)
impl PocketCuts { pub fn parts(&self) -> &[PocketCut]; pub fn cut<'a>(&mut self, set: &mut PocketSet /* coi margini negli edges */, table: &SeamTable, outline: impl Fn(u32) -> Option<&'a PatternPiece>, first_label: u32, ws: &mut PocketWorkspace, cut_ws: Option<&mut AllowanceWorkspace> /* None: solo se ci sta */); }
impl PocketCut { pub fn print(&self) -> PrintPiece<'_>; pub fn room(&self) -> [DVec2; 2]; pub fn anchor(&self) -> DVec2; }   PatternScene::pockets() -> (&PocketSet, &PocketCuts)
pub(crate) fn print_pockets(set: &PocketSet, cuts: &PocketCuts) -> mou_io::pdf::Pockets;
// R/crates/mou-core/src/update.rs   (campi assenti se vuoti)
PatternView { pockets: Vec<PocketView>, pocket_edges: Vec<ClosureEdgeView>, pocket_marks: Vec<ClosureMarkView> }   InteractionView.pocket: Option<PocketChip { curve, on, problem }>
pub struct PocketView { curve, problem: Option<PocketProblem>, label: u32, sides: PocketSides, open_mm: f64 }   ExtraKind::Pocket   SewingStepKind::Pocket
pub enum PocketProblem { Short, Zip, Slit, Gathered, Shape }   pub enum PocketSides { Both, Right, One }
// R/crates/mou-io/src/pdf/pocket.rs   (tipi T1, corpo T5): elenco dei pezzi = capo, paramonture, sacchi, cinturini
pub struct Pockets { pub pockets: Vec<PocketNote> }   // Pockets::NONE; PrintMeta.pockets: &Pockets; NestedSizes.pockets: &[&Pockets]
pub struct PocketNote { pub id: u32, pub label: u32, pub seam: u32, pub both: bool, pub right_only: bool, pub open_mm: [f64; 2], pub sewn: Vec<(u32, u32, [f64; 2])>, pub margin_mm: f64, pub refused: Option<PocketRefusal> }
```

## Task
**T1. Dato e impalcatura** — `core`. Primo commit entro 15 minuti.
- File: `R/crates/mou-core/src/{closures.rs,edit.rs,command.rs,pieces.rs,update.rs,engine.rs,scene/mod.rs,scene/nest.rs}`; gli scheletri di `scene/pockets.rs`, `scene/closures/pockets.rs`, `engine/pocket.rs`; `R/crates/mou-io/src/pdf.rs` (due campi) e `pdf/pocket.rs` (tipi); typegen.
- Accettazione: i file senza tasche fanno il giro uguali al byte; ordine `(curve, kind)` zip < slit < pocket; una copia congelata del `ClosureKind` di oggi rifiuta `"pocket"`; 119, 201 e NaN rifiutati; Annulla ridà gli stessi byte; clippy, wasm e typegen verdi.

**T2. Sacco** — `geometra`. Parte a tempo 0.
- File: `R/crates/mou-pattern/src/pocket.rs` (nuovo), riga in `lib.rs`, `R/crates/mou-pattern/tests/pocket_props.rs`, `R/benches/benches/pattern_real.rs`.
- Accettazione (proptest, tratti con raggio ≥ 150 mm, nei due versi): i punti di edge 0 sono quelli del tratto, bit per bit, lunghi `span` entro 0,01 mm; contorno semplice (`orient2d`); edge 1 tutto dal lato opposto al pezzo; scatola ≤ 175 × 290 mm; `label_room_mm ≥ 55` (ci passa una mano); drittofilo del pezzo; zero allocazioni a buffer cresciuti; `pattern/pocket_bag` ≤ 20 µs.

**T3. Dove, quanto, quali lati** — `core`. Dopo T1.
- File: `R/crates/mou-core/src/scene/closures/pockets.rs`, `R/crates/mou-core/src/engine/pocket.rs` (chip e `SetPocket` sul modello di `engine/slit.rs`); test `R/crates/mou-core/tests/{pockets.rs,pocket_golden.rs}`.
- Accettazione (13 golden × 9 taglie): il chip c'è solo sulle cuciture di fianco di gonne, pantaloni, abiti e tuta, mai su princesse, interno gamba o corpetto; con la cerniera al fianco `sides = Right`; spacco, gonna corta e cucitura arricciata danno il loro `problem`; il tratto sta dentro un solo edge per lato, altrimenti `shape`; `Entry` e `garment_revision` identici con e senza; `scene/pockets` ≤ 0,2 ms.

**T4. Pezzi, tavolo, tela, annidato** — `core`. Dopo T1; T2 e T3 si collegano quando arrivano.
- File: `R/crates/mou-core/src/scene/{pockets.rs,pattern.rs,nest.rs}`; test `R/crates/mou-core/tests/{pocket_table.rs,pockets_no_alloc.rs}`.
- Accettazione: bordo del sacco uguale al tratto del pezzo `sides[0]` entro 0,01 mm, e sull'altro pezzo entro la differenza della cucitura; ogni sacco è `mirrored_pair`, anche a Specchio spento; margine del capo sul tratto ≥ 15 mm e bordi tagliati coincidenti; passo `pocket` prima della sua cucitura; la tela cresce; ordine capo, paramonture, sacchi, cinturini; senza tasche vista e PDF golden uguali al byte; zero blocchi allocati a riposo.

**T5. PDF** — `sviluppatore`. Dopo T1.
- File: `R/crates/mou-io/src/pdf/pocket.rs`, `R/crates/mou-io/src/pdf.rs`; test `R/crates/mou-core/tests/pocket_pdf.rs`.
- Accettazione (gonna, pantaloni e abito alla 44, e annidato 38–54): «Sacco tasca sinistra: tagliare 2, uno specchiato»; «cuci a 1 cm dal bordo»; stessa lettera su sacco e sui due pezzi; cerchietti «apertura»; i quattro passi prima della cucitura di fianco; «solo a destra: a sinistra c'è la cerniera»; «puoi tagliare i sacchi in fodera»; con `Pockets::NONE` byte uguali; `MOU_POCKET_OUT` scrive in `R/out/prove/M8/tasca/`.

**T6. UI ed esempio** — `sviluppatore`. Dopo T1.
- File: `R/apps/web/src/ui/{PocketRow.tsx,pocketLogic.ts,pocket.test.ts}` (nuovi), `ui/{bandLogic.ts,ExtraPiece.tsx,PatternTable.tsx,LinesBar.tsx}`, `strings.ts`, `core/{fakeClient.ts,examples.ts}`, `R/apps/web/e2e/pocket.spec.ts`.
- Accettazione: interruttore «Tasca» solo dove c'è `interaction.pocket`; dopo un tocco `extra-pocket` è sul tavolo al primo aggiornamento, con tratto e lettera sui due pezzi; un Annulla la toglie; una frase per ognuna delle 5 chiavi; chiave di `extraPaths` con il `kind`.

## Partenza e chiusura
- 20:45: T1 e T2. Al commit di T1, verso le 21:00: T3, T4, T5 e T6 insieme, cinque task con T2. Nessun file è di due task; solo T1 tocca `pdf.rs` prima di T5 e `pattern.rs` prima di T4.
- Chiude il coordinatore: `check.mjs`, PDF in `R/out/prove/M8/tasca/`, riga in «Prove in tela da fare», D195, e il `revisore` con una domanda precisa sul verso dei sacchi.

## Rischi
- **Criterio del fianco**: 35° e «attraversa i fianchi» sono stime. `pocket_golden.rs` le fissa sui 13 capi; un capo dell'utente con il fianco spostato può non avere l'interruttore.
- **Stessa forma sui due pezzi**: regge finché i due lati della cucitura si somigliano. Se il raggio del tratto è sotto 150 mm, `shape`.
- **Annidato**: una gonna corta può avere la tasca alla 54 e `short` alla 38, e allora la stampa insieme dà `structure`.
- **T4 dipende da due task**: con gli stub parte subito, ma la prova vera arriva negli ultimi 20 minuti.

## Decisioni dell'utente
- Il formato (`kind:"pocket"`) resta sul branch finché non dice sì a `main`.
- Da confermare in tela: 70, 150, 190 e 270 mm, e la cucitura della tasca a 1 cm.

## Che cosa tagliare per primo
1. L'esempio negli Esempi.
2. La frase sulla fodera.
3. L'interruttore in Linee: resta solo sul tavolo.

Non si tagliano mai: lunghezze uguali, coppia specchiata, nessuna tasca sul lato della cerniera, rifiuto della versione vecchia.

## Non verificato
- Il nome TypeScript del chip delle chiusure.
- Che `ClosureEdge.open_mm` basti a `Wide` così com'è per un tratto in mezzo alla cucitura (lo spacco lo usa solo da un capo).
- Se il margine `Wide` del tratto entra nel conto di `same_garment`.

## Il tratto oltre la giunzione del fianco (fatto)
Nei pantaloni e nella tuta il fianco è due linee che si incontrano ai fianchi, 218–227 mm sotto il capo alto secondo la taglia. Prima il tratto (190 mm) doveva finire lì: partiva 28–37 mm sotto la vita invece di 70, e con una paramontura non c'era posto (`facing`).
- **Regola**: il tratto può stare su due cuciture consecutive della stessa catena, se su tutti e due i pezzi i due bordi sono vicini nel contorno e proseguono con una svolta entro 25° (`goes_on`). Alle nove taglie la svolta è al più 11,2°. Così parte a 70 mm come negli altri capi; apertura 150 mm, da 90 a 240.
- **Paramontura in vita**: convive con la tasca, che parte 10 mm sotto (`max(70, paramontura + 10)`). Il sacco non si prende nella paramontura. Provato a 45, 60 e 80 mm, taglie 38, 44 e 54.
- **Resta il rifiuto** (`facing` o `shape`) se alla giunzione c'è un angolo o una pince e il tratto non può salire sopra.
- **Dato**: `SeamPocket::below` e `PocketNote::below` sono la seconda cucitura; `PocketSet::edges` ha due bordi per pezzo, prima quelli in alto. Il file non cambia: una tasca già salvata sui pantaloni scende di circa 40 mm quando si riapre.
- **Sacco**: `join` unisce i punti dei due bordi in un bordo solo; `pocket_bag` è come prima. Lungo come il tratto entro 0,01 mm sui due pezzi.
- **Passi**: i sacchi si cuciono prima della cucitura di sopra; quella si ferma al primo cerchietto, quella di sotto comincia dal secondo.
- **Tutti e due i pezzi**: il sacco si prova sulla cucitura di ognuno; se una delle due curva più stretto di 150 mm la tasca è rifiutata (`shape`).
