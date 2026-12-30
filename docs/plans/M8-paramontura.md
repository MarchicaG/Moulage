# Paramontura: piano di lavoro (M8 §2 punto 4)

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

R = la radice del repository. Letti: `R/CLAUDE.md`, `R/docs/PROGRESS.md`, `R/docs/plans/M8.md`, D162–D189 in `R/docs/DECISIONS.md`, il codice di cinturino, cerniera, spacco, anelli, margini, PDF e UI. Nessuna richiesta contraddice `CLAUDE.md`.

## Obiettivo e criterio
Un tocco su scollo, giromanica o vita mette la paramontura: i pezzi compaiono subito sul tavolo, e il PDF ha pezzi, lettera, tacche, tela adesiva, drittofilo e passi. Chiusa quando, sui 13 capi golden alle nove taglie, per ogni paramontura che regge:
- il bordo cucito è lungo come il bordo del capo entro 0,01 mm, e così i due capi di ogni cucitura tra pezzi di paramontura;
- senza paramonture vista, PDF e file sono uguali al byte a oggi;
- i controlli di `R/scripts/check.mjs` sono verdi, col solo rosso voluto di `file_forever` (`m7-pantaloni`, D191).

## Scelte
1. **Dato**: voce `{curve, mm, kind:"facing"}` in `edges.bands`; `kind` non si scrive per il cinturino, quindi i file di oggi restano uguali. In memoria è una seconda lista dentro `Bands`, come gli spacchi (D183): chi legge i cinturini non cambia.
2. **Versione vecchia**: `BandRepr` ha `deny_unknown_fields` (`R/crates/mou-core/src/bands.rs:139`), quindi il file è rifiutato intero. `FILE_SCHEMA` resta 1.
3. **Dove**: sui bordi che `Entry::finish` nomina (scollo, bordo in alto, seno, giromanica senza manica, vita). Orli e fondo manica no; giromanica con manica è `sewn`; senza verdetto niente interruttore.
4. **Pezzi**: uno per ogni pezzo del capo lungo l'anello, tagliato alle stesse cuciture, nel riferimento di quel pezzo. Così drittofilo, piega («tagliare 1 sulla piega») e coppia («tagliare 2») sono quelli del capo.
5. **Forma**: il bordo cucito è il bordo del capo spostato solo con moti rigidi, quindi lungo uguale per costruzione. I capi sono il tratto della cucitura del capo, lungo esattamente `w`. Il bordo interno non si cuce: parallela lisciata.
6. **Pince**: il tratto oltre la pince ruota attorno alla punta finché le bocche coincidono; lì va una tacca. Resta fermo il tratto che tocca la piega.
7. **Larghezza**: 60 mm fissi, senza cursore. È uguale su tutto l'anello: `w = min(60, cucitura di capo più corta)`, e metà spalla se oltre c'è un altro bordo libero. Sotto 25 mm è `narrow` e resta la frase dello sbieco.
8. **Scollo e giromanica vicini**: due paramonture che si toccano a metà spalla. Quella unica chiede di rivoltare dalle spalle, che non è da principianti.
9. **Aperture**: la paramontura finisce a ogni apertura che arriva al bordo (cerniera, apertura trovata, centro aperto). Non ne copre nessuna, quindi «ci si entra?» non cambia.
10. **Cerniera**: il capo `turned` ha 10 mm di margine, si ripiega di 15 mm (5 dai denti) e si ferma a mano sul nastro. È l'accorciamento, senza geometria nuova. Se la cucitura c'è due volte: «a sinistra ripiega, a destra cuci».
11. **Stesso bordo**: con il cinturino vince il cinturino (`band`), anche nel file che li ha tutti e due. Nella UI i due interruttori sono una scelta sola, in un passo di Annulla. Spacco che parte dal bordo: `slit`. Bordo arricciato: `gathered`.
12. **Margini**: bordo cucito come il bordo del capo, capi cuciti come la cucitura del capo, piega e bordo interno 0 (zigzag). Così i bordi tagliati coincidono.
13. **Ordine negli elenchi**: pezzi, paramonture, cinturini. I cinturini devono restare ultimi per `fabric_need_either_way`, `Bands::part_of` e le strisce. La lettera viene dopo quelle dei cinturini.
14. **Annidato**: le paramonture passano come pezzi normali, allineate sul primo punto del bordo cucito. Se tra le taglie cambiano parti o presenza, vale il rifiuto `structure` che c'è già; le taglie singole si stampano.
15. **Addosso**: non si simula e non si disegna, perché sta dentro. Il bordo resta il bordo finito di oggi, già rigido ×2. Il capo non ricade (`garment_revision` fermo). La UI lo dice: «Sta dentro il capo: addosso non si vede.»

## Interfacce (fissate da T1, così gli altri partono insieme)
```rust
// R/crates/mou-pattern/src/facing.rs   (T2; edge 0 = bordo cucito, 1 = capo B, 2 = interno, 3 = capo A)
pub const FACING_WIDTH_MM: f64 = 60.0; pub const FACING_MIN_MM: f64 = 25.0; pub const FACING_TURN_MM: f64 = 15.0;
pub struct FacingInput<'a> { pub table: &'a SeamTable, pub pieces: &'a [RingPiece<'a>], pub rings: &'a Rings, pub ring: usize }
pub struct FacingSpec<'a> { pub width_mm: f64, pub open: &'a [BandCorner] }   // dove un'apertura arriva all'anello
pub enum FacingEnd { Fold, Sewn { seam: u32 }, Turned }
pub struct FacingPart { pub piece: u32, pub copy: bool, pub ends: [FacingEnd; 2], pub sewn_mm: f64, pub edges: Range<u32>, pub darts: Range<u32> }
pub struct FacingPiece { pub width_mm: f64, pub parts: Vec<FacingPart>, pub dart_at_mm: Vec<f64>, pub ring_edges: Vec<RingEdge>, /* privati */ }
impl FacingPiece { pub fn new() -> Self; pub fn clear(&mut self); pub fn outline(&self, part: usize, out: &mut PatternPiece); }
pub enum FacingError { NotClosed, Gathered, Narrow, Shape }
pub fn facing(i: &FacingInput<'_>, s: &FacingSpec<'_>, ws: &mut FacingWorkspace, out: &mut FacingPiece) -> Result<(), FacingError>;
// R/crates/mou-core/src/bands.rs, edit.rs   (T1)
impl Bands { pub fn facing(&self, c: CurveId) -> Option<f64>; pub fn facings(&self) -> impl ExactSizeIterator<Item = (CurveId, f64)> + '_; pub(crate) fn set_facing(&mut self, c: CurveId, mm: Option<f64>) -> Option<f64>; }
pub fn validate_facing(mm: f64) -> Result<(), EditError>;                   // 30..=80; is_empty() vale per le due liste
pub const FACING_DEFAULT_MM: f64 = 60.0;                                   // la larghezza che manda la UI; in TypeScript con lo stesso nome
Edit::SetFacing { curve: CurveId, mm: Option<f64> }                         // EditLabel::SetFacing, MergeKey::Facing(curve)
// R/crates/mou-core/src/update.rs   (T1; campi assenti se vuoti)
PatternView { faceable: Vec<CurveId>, facings: Vec<FacingView>, facing_edges: Vec<BandEdgeView> }   // extras: paramonture prima dei cinturini
pub struct FacingView { curve, width_mm: f64, problem: Option<FacingProblem>, label: u32, at: /* chiave del posto di EntryView */, ring_mm: f64, turned: bool }
// `at: Option<EntryPlace>`: null finché `entry` tace
pub enum FacingProblem { NotClosed, Sewn, Taken, Band, Slit, Gathered, Narrow, Shape }
ExtraKind::Facing (band = indice in `facings`, fold = il capo sulla piega del tessuto, vuoto senza); SewingStepKind::Facing; FabricView.interfacing_mm: Option<f64>
// R/crates/mou-core/src/scene/facings.rs   (T3)
pub struct FacingSet; impl FacingSet { pub fn facings(&self) -> &[GarmentFacing]; pub fn parts(&self) -> &[FacingCut]; pub fn faced(&self, ring: u32) -> bool;
  pub fn resolve(&mut self, doc: &Bands, input: &BandsInput<'_>, bands: &BandSet, work: &mut BandWork); pub fn cut(&mut self, ws: &mut AllowanceWorkspace, work: &mut FacingCutWork);
  pub fn set_margins(&mut self, of: impl Fn(u32, u32) -> Option<f64>); pub fn set_names(&mut self, entry: Option<&Entry>, of: impl Fn(u32, &mut String)); pub fn interfacing_mm(&self) -> Option<f64>; }
  // resolve() viene subito dopo BandSet::resolve sugli stessi dati: ne usa anelli e aperture. Tela adesiva alta 900 mm.
impl FacingCut { pub fn print(&self) -> PrintPiece<'_>; pub fn room(&self) -> [DVec2; 2]; pub fn anchor(&self) -> DVec2; }
pub(crate) fn print_facings(set: &FacingSet, entry: Option<&Entry>) -> mou_io::pdf::Facings;
// R/crates/mou-io/src/pdf/facing.rs   (tipi T1, corpo T4)
pub struct Facings { pub facings: Vec<Facing> }   // Facings::NONE; PrintMeta.facings: &Facings; NestedSizes.facings: &[&Facings]
pub struct Facing { pub id: u32, pub label: u32, pub at: Option<EdgingKind>, pub width_mm: f64, pub ring_mm: f64, pub parts: Vec<FacingPartNote>, pub sewn_edges: Vec<(u32, u32)>, pub refused: Option<FacingRefusal>, pub interfacing_mm: f64 }
pub struct FacingPartNote { pub ends: [FacingEndNote; 2], pub darts_mm: Vec<f64> }   // Fold | Sewn | Turned { left_only: bool }
pub enum FacingRefusal { NotClosed, Sewn, Taken, Band, Slit, Gathered, Narrow, Shape }   // come FacingProblem
```

## Task
**T1. Dato e impalcatura** — `core`. Nessuna dipendenza.
- File: `R/crates/mou-core/src/{bands.rs,edit.rs,pieces.rs,update.rs,engine.rs,engine/zip.rs,scene/nest.rs}`; `R/crates/mou-io/src/pdf.rs` (solo i due campi) e `pdf/facing.rs` (solo i tipi); typegen in `R/apps/web/src/generated/`.
- Fa: `kind`, `SetFacing`, tipi di vista e di stampa vuoti, i siti di `PrintMeta` con `&Facings::NONE`, `zips_wanted` anche per le paramonture.
- Accettazione: i file senza paramontura fanno il giro uguali al byte (`file_json.rs`, `edges_model.rs`; `file_forever` com'è oggi); una voce di solo cinturino non ha `kind`; una copia congelata del `BandRepr` di oggi rifiuta la voce `facing`; ordine `(curve, kind)`; 29,9, 80,1 e NaN rifiutati; Annulla e Ripeti ridanno gli stessi byte; typegen, clippy e wasm verdi.

**T2. Geometria** — `geometra`. Nessuna dipendenza: parte con T1.
- File: `R/crates/mou-pattern/src/facing.rs` (nuovo), una riga in `lib.rs`, `R/crates/mou-pattern/tests/facing_props.rs`, `R/benches/benches/pattern_real.rs`.
- Accettazione, su pezzi fatti a mano e proptest (bordi lisci a caso, 0–2 pince, piega, coppia): `|len(edge 0) − Σ printed_mm| ≤ 0,01 mm`; ogni capo `Sewn` lungo `width_mm` entro 0,01; bocche chiuse entro 1e-6; contorno semplice (`mou_math::orient2d`, `Contact::None`); bordo interno tra 0,6 w e 1,2 w da edge 0; il capo `Fold` sta sulla retta della piega; spalla da 100 mm con due bordi liberi dà w = 50, da 40 dà `Narrow`; zero allocazioni a buffer cresciuti; `pattern/facing` ≤ 0,1 ms.

**T3. Scena** — `core`. Dipende da T1; T2 si collega quando arriva, fino ad allora lo stub dà `Shape`.
- File: `R/crates/mou-core/src/scene/facings.rs` (nuovo), `scene/{pattern.rs,nest.rs,zips.rs,mod.rs}`, `engine.rs`; test `R/crates/mou-core/tests/{facings.rs,facing_golden.rs,facings_no_alloc.rs}`.
- Fa: `FacingSet` dopo i cinturini e prima del verdetto, riusando `BandsInput`, `BandWork::find_openings` e `slit_on`; `faceable` da `Entry::finish`; `extras`, `pages.extras`, tela e `interfacing_mm`; passo `Facing` dopo cuciture e cerniere che toccano l'anello, prima dell'orlo; `print_edging` salta gli anelli con paramontura; annidato come da scelta 14.
- Accettazione (13 golden × 9 taglie, una paramontura su ogni linea `faceable`): le due uguaglianze a 0,01 mm contro `RingEdge::printed_mm`; nessun `AllowanceError`; `Entry` identico con e senza; `garment_revision` fermo; cinturino, spacco e arricciatura danno il loro `problem`; senza paramonture vista e PDF golden uguali al byte; a riposo 0 blocchi allocati, in un gesto solo quelli misurati di `cut_line`; `scene/facings_abito` ≤ 0,3 ms e `scene/pattern_update` entro 16 ms.

**T4. PDF** — `sviluppatore`. Dipende da T1; le prove vere da T3.
- File: `R/crates/mou-io/src/pdf/facing.rs`, `R/crates/mou-io/src/pdf.rs` (elenco pezzi, lettere, passi, tela); test `R/crates/mou-core/tests/facing_pdf.rs`.
- Sul pezzo: «Paramontura scollo – Davanti», copie del pezzo del capo più «+ 1 in tela adesiva», lettera su edge 0 e sui bordi del capo, tacca «pince», «ripiega 1,5 cm» sui capi `Turned`.
- In copertina, in quest'ordine: stira la tela adesiva; unisci i pezzi e fai lo zigzag sul bordo interno; dritto contro dritto, cuciture su cuciture; rifila a 5 mm e intacca le curve; sottopunto a 2 mm; rivolta, stira, ferma a mano su cuciture e nastro.
- Accettazione: corpetto (scollo e due giri), gonna (vita con pince e cerniera al fianco) e abito (cerniera dietro), alla 44 e annidato 38–54: nome, copie, «tela adesiva», stessa lettera su capo e paramontura, passo dopo l'ultima cucitura o cerniera dell'anello e prima dell'orlo; con `Facings::NONE` byte uguali a oggi; `MOU_FACING_OUT` scrive in `R/out/prove/M8/paramontura/`.

**T5. UI** — `sviluppatore`. Dipende da T1 (tipi generati e client finto).
- File: `R/apps/web/src/ui/{FacingRow.tsx,facingLogic.ts,facing.test.ts}` (nuovi), `ui/{bandLogic.ts,ExtraPiece.tsx,PatternTable.tsx,LinesBar.tsx}`, `strings.ts`, `core/fakeClient.ts`, `R/apps/web/e2e/facing.spec.ts`.
- Accettazione: interruttore «Paramontura» solo sulle linee `faceable`; dopo un tocco il pezzo `extra-facing` è sul tavolo al primo aggiornamento, con la lettera sul bordo; un Annulla lo toglie; in vita accendere Paramontura con Cinturino acceso ne lascia uno solo in un passo di Annulla; frase per ognuna delle 8 chiavi di `FacingProblem`; chiave di `extraPaths` con il `kind` (oggi `band-part` si scontrerebbe).

**T6. Chiusura** — `sviluppatore`. Dipende da T2–T5.
- Un esempio con paramontura in `R/apps/web/src/core/examples.ts`; PDF in `R/out/prove/M8/paramontura/`; riga in «Prove in tela da fare»; D194; «Da paramontura» in `R/docs/plans/M8.md`; `R/docs/PROGRESS.md`; `node scripts/check.mjs`; poi il `revisore`.

## Parallelo
- Tempo 0: T1 (`core`) e T2 (`geometra`); non hanno file in comune.
- Dopo T1, circa 30 minuti: T3 (`core`) e T4 (`sviluppatore`), poi T5. T5 può andare insieme a T4 con un quarto autore: Rust contro TypeScript, nessun file condiviso.
- L'unico file toccato da due task è `R/crates/mou-io/src/pdf.rs`: T1 vi aggiunge solo i due campi, prima che T4 parta.

## Rischi
- **Parallela interna** su scolli a V o quadri e sugli angoli convessi: se non è semplice, T2 dà `Shape` e resta lo sbieco. Mai un pezzo sbagliato.
- **Allocazioni**: `cut_line` alloca 3–6 blocchi a pezzo in `i_overlay` (già misurato). Le paramonture si tagliano solo se l'insieme cambia, come i cinturini; i limiti di `app*_no_alloc` possono andare rimisurati.
- **Annidato**: una spalla che scende sotto 25 mm solo alle taglie piccole dà `structure` a tutta la stampa. È dichiarato, non gestito per gruppi.
- **Nome del posto**: viene dal verdetto, che si calcola dopo i cinturini. I nomi si scrivono quando c'è (`set_names`); senza, «Paramontura – Davanti».

## Decisioni dell'utente
- Il formato (`kind:"facing"`) resta sul branch finché non dice sì a `main`.
- Da confermare in tela: 60 mm, 25 mm, ripiego di 15 mm, due paramonture che si toccano a metà spalla.

## Che cosa tagliare per primo
1. L'interruttore sul corpo e in Linee: resta solo sul tavolo.
2. I centimetri di tela adesiva in copertina: resta «+ 1 in tela adesiva» sul pezzo.
3. L'esempio negli Esempi.
4. Le parole «solo a sinistra»: si dice «ripiega dove c'è la cerniera».

Non si tagliano mai: lunghezze uguali, pince chiuse, piega, esclusione con cinturino e spacco, rifiuto della versione vecchia.

## Non verificato
- Come l'app mostra all'utente un file rifiutato al caricamento.
- Il margine predefinito di un bordo libero che non è un orlo.
- Il nome TypeScript della chiave del posto in `EntryView`.
