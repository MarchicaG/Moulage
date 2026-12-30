# M10 — Colletto da camicia e polsino

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

R = radice del repository. Piano da sola lettura del codice: **nessun test lanciato, nessun file toccato**. Letti `CLAUDE.md`, `docs/PLAN.md`, `docs/plans/M8*.md`, D185–D213 e il codice citato. Percorsi relativi a R. «Da provare» segna ciò che è dedotto e non misurato.

**Obiettivo.** Un tocco sullo scollo mette il colletto da camicia, un tocco sul fondo manica il polsino: pezzi sul tavolo e nel PDF con i passi, e il capo addosso li mostra. `camicetta` diventa una camicia, `abito-chemisier` uno chemisier.
**Finito quando**, su `camicetta`, `abito-chemisier` e sul golden nuovo `camicia`, alle nove taglie:
- listino = scollo più capi delle sormonte, vela = bordo alto del listino tra i centri, polsino = fondo manica cucito: ognuno entro 0,01 mm, tacche alla stessa frazione; cuciture dei golden sotto 1 mm;
- senza colletto e polsino, file, viste e PDF dei 18 golden sono uguali al byte;
- `gpu/sim_abito_fall` entro 8 ms, `gpu/main` entro 6, `node scripts/check.mjs` verde, revisione senza gravi, PDF in `out/prove/M10/` e riga in «Prove in tela da fare».

**Rispetto a `CLAUDE.md`.** Nessuna richiesta lo contraddice. Due cose da sapere: la M10 è fuori dalla roadmap di `docs/PLAN.md`, come la M8; e il piano nomina i colletti solo tra i capi simulati a più strati (`PLAN.md:262`), che qui non si fanno (§3).

## 1. Che cosa si fa per primo e che cosa no

- **Un solo colletto: da camicia, con listino** (due pezzi, listino e vela). È quello che fa di `camicetta` una camicia. Si disegna dalla sola *lunghezza* dello scollo, quindi combacia per costruzione a ogni taglia. Lo scollo di `camicetta` è già alla base del collo: 361–385 mm senza agio, 412–431 con 10 mm (`crates/mou-core/tests/entry_golden.rs:100`).
- **Un solo polsino: dritto**, rettangolo piegato in due, cioè il pezzo del cinturino (`mou_pattern::band`). Chiuso se la mano passa, altrimenti con un'apertura nella cucitura della manica e un bottone.
- **Fuori dalla prima versione:** collo piatto (copia la forma dello scollo: è una paramontura rovesciata, e il volant sullo scollo a ×2 gli somiglia già); solo listino, alla coreana (stesso pezzo senza vela: un `kind` in più, dopo); rever e collo a un pezzo; fessino a torre o a sbieco tagliato in mezzo alla manica; polsino doppio; pieghe al polso; sottocollo ridotto di 2 mm; colletto simulato.

| Misura | Valore | Da dove viene |
| --- | --- | --- |
| Listino, altezza `h` | 30 mm, fissa | 2,5–4 cm (Minerva); 2,5 cm (Fabrics-store) |
| Risalita del listino ai capi `c` | 15 mm | 1–1,5 cm (Minerva); 2 cm (Fabrics-store) |
| Vela al centro dietro `d` | 45 mm (nel file 40–60) | 4,5 cm (Fabrics-store); almeno 0,5–1 cm più del listino (Minerva) |
| Discesa del bordo collo della vela `q` | 20 mm | disegno Fabrics-store: 4 cm di vuoto al centro dietro contro 2 di risalita |
| Punta `p` | 70 mm, 15 in fuori | scelta nostra: in Fabrics-store il lato è lungo 5 cm e va 2 cm in fuori (7,5 cm è solo il segno sulla riga del centro davanti) |
| Margini di colletto e polsino | 10 mm, rifilati a 5 | 1 cm rifilato a 6 mm (Fabrics-store) |
| Polsino, altezza finita | 60 mm (30–100, passo 5) | scelta nostra: nessuna fonte trovata (l'esempio Fabrics-store è 3,8 cm) |
| Sormonta del polsino | 20 mm | scelta nostra, per il bottone da 12 |
| Apertura nella cucitura | 80 mm, +10 fino a 120 | 3 pollici (Sewguide); sbieco continuo 7–10 cm (Minerva) |
| Mano | 187 mm + 20 | ANSUR II, già in `mou-mesh/src/body/passage.rs:61` e `scene/entry.rs:123` |

Le misure di Aldrich non sono state trovate in rete: restano da confrontare sul libro. Tutte le misure nostre vanno confermate in tela.

## 2. Come si disegnano i pezzi (mm, f64)

**Listino.**
- `N` = somma di `RingEdge::sewn_mm` sull'anello dello scollo, da centro davanti a centro davanti (pince e arricciature già dentro, agio compreso perché il cartamodello nasce dalla superficie con agio).
- `ℓ` = lunghezza del capo alto della sormonta, letta sulla sormonta vera (`Lap::strip`), non presa uguale a `e`; 0 se il colletto finisce a filo. `S = N + 2ℓ` è il numero dato a `waistband` (`BandSpec::lap_mm = ℓ`): listino e scollo sono un numero solo, non due che concordano.
- Bordo cucito: da ogni capo un arco lungo `A` = 120 che sale di `c`, raggio `R` da `c = R(1 − cos(A/R))` (≈ 478); in mezzo dritto per `S − 2A`. `A` e `R` non dipendono dalla taglia: i primi 120 mm sono uguali a ogni taglia e cambia solo il tratto dritto dietro. Campionato a 2 mm, la spezzata è più corta dell'arco di meno di 0,001 mm.
- Bordo alto: parallela a `h`, archi di raggio `R − h`, quindi più corto di `2·A·h/R` ≈ 15 mm: è ciò che lo tiene contro il collo. Capi perpendicolari al bordo cucito, angolo alto tondo di raggio 12, che deve restare oltre il centro: sotto `ℓ` = 12,2 il raggio si riduce, a filo l'angolo è vivo (T2).
- Tacche dalle `BandNotch`, alla stessa `s`: centro davanti a `ℓ` dai capi, spalle, centro dietro. Asola lungo il listino, da 3 mm oltre il centro, lunga Ø + 3, sul capo destro di chi indossa; croce del bottone sull'altro (regola di D199).

**Vela.**
- `U` = lunghezza del bordo alto del listino tra le due tacche del centro, misurata sulla spezzata (in formula `S − 2A + 2(A − ℓ)(R − h)/R`).
- Bordo collo: dritto in mezzo, e da ogni capo un arco lungo `(A − ℓ)(R − h)/R` che **scende** di `q`: curva opposta a quella del listino, come nel disegno classico. Lungo `U` per costruzione; tacche di spalla e di centro dietro alla stessa frazione, sul bordo alto dritte sopra quelle dello scollo, lungo il raggio.
- Bordo esterno: parallela a `d` nel tratto dritto; capo dal centro alla punta, lungo `p` e 15 mm in fuori sul tavolo (centro dietro verticale), non dalla perpendicolare al bordo, che lì è già inclinata di 23°: le due punte si accavallerebbero (T2); una curva liscia riporta alla parallela dove comincia l'arco. Contorno semplice (`orient2d`), altrimenti `shape`.
- Alla 44 con bottoni da 12 (stima a mano): `N` = 426,2, `S` ≈ 456,4, `U` ≈ 413,0. `S < 2A + 40` dà `short`.

**Polsino.**
- `W` = `Ring::sewn_mm` dell'anello del fondo manica (`Round::Hand(true)`, `scene/entry.rs:1698`). Rettangolo di `waistband` con `around: Some(true)`: lungo `W`, più 20 di sormonta se si apre; alto due volte l'altezza, piegato; margini 10.
- Si apre se `W < mano + 20` (`girths.hand.needed_mm() + JUST_ROOM_MM`), taglia per taglia. `camicetta` (288–355 mm) resta chiuso; una manica lunga arricciata al polso (circa 185) si apre. Nell'annidato va per gruppi di taglie, come il cinturino (D189).
- Apertura: gli ultimi 80 mm della cucitura della manica che arriva all'anello (con due cuciture, quella più indietro sul corpo neutro), allungata di 10 alla volta fino a 120 finché la mano passa. Derivata, non nel file, come l'apertura di D116. Su tutte e due le maniche. I margini non cambiano: stirati aperti e fermati.
- **La manica finita finisce dove l'utente l'ha disegnata, polsino compreso** (cambiato il 29-12: un polsino di 60 oltre una linea al polso copre mezza mano). La linea resta la cucitura, ma il tocco che mette il polsino la fa **salire lungo il braccio dell'altezza**, nello stesso passo di Annulla (`Command::SetCuff`: un `SetCuff` e un `MoveNode` per nodo). Mentre si trascina il cursore cambia solo l'altezza del polsino (l'anteprima: né la manica né il capo indossato si rifanno); al rilascio la linea si sposta della differenza, una volta. Togliere il polsino la riporta giù. Pezzi, anello, apertura per la mano, capo indossato e taglie seguono da soli: i nodi sono punti del corpo.
  - **Come si muove un nodo:** sulla pelle, lungo la curva ad angolo costante intorno all'asse del braccio (due rette che si incontrano al gomito, perché il braccio è piegato di circa 30°), per un arco lungo quanto l'altezza. La curva dipende solo dal corpo e dal punto: salire e scendere della stessa misura riporta allo stesso posto, e i nodi non si scavalcano. L'anello resta chiuso, le cuciture e i segni vi restano attaccati; un nodo intermedio della cucitura che il fondo supererebbe scivola su, tra il fondo e il nodo dopo.
  - **Nessuna deriva:** in una sessione il core ricorda dove la linea era disegnata e parte sempre da lì.
  - **Un polsino con la linea non salita non esiste** (decisione del 29-12, senza campo nel file): dove la manica era disegnata è sempre l'altezza del polsino sotto la linea. Perciò l'altezza si ferma al posto che c'è (`CuffChip.mostMm`, a passi di 5; manica corta della `camicetta`: 55–65 secondo la taglia): il cursore si ferma lì e la riga dice perché. Sotto i 30 mm di posto il polsino è rifiutato prima del tocco: fino alla linea sopra servono almeno 6 cm (30 di polsino e 30 di manica). Annulla, salvare, stampare o qualunque altra modifica durante il trascinamento prima finiscono il gesto (`Engine::settle_cuff`). `Edit::SetCuff` dalla UI è `malformed`.
  - **Riaperto il file** alla stessa taglia, cambiare o togliere il polsino riporta il fondo dov'era disegnato entro 0,05 mm (38, 44, 54; `cuff_length.rs`). Se una linea trascinata a mano è al polso, sotto non c'è braccio: resta dov'è. Un nodo intermedio della cucitura che era scivolato su resta su.
  - **Limite:** salvato a un'altra taglia di quella del tocco e riaperto, togliere il polsino sbaglia fino a 4,6 mm su una manica lunga e fino a 25 mm su una corta (tra 38 e 54): lo stesso tratto di pelle è lungo diversamente. Nella stessa sessione è esatto. Misurare sul corpo neutro lo annulla, ma la manica finita sbaglierebbe allora alla taglia su cui si lavora (fino a 3 mm la lunga, 6 e più la corta): scartato. Per toglierlo serve un campo nel file con il punto disegnato.
  - **Le taglie insieme** (`scene/nest/turn.rs`): il contorno di un pezzo comincia dal mezzo lato più piccolo della mesh, e con il fondo salito può cominciare da un altro lato a un'altra taglia (`camicetta` e `corpetto-manica` alla 38 con 55 mm). Prima di confrontarle e disegnarle una taglia così è girata sui numeri della più grande: stesso anello di lati, mai uno specchio. Un lato si riconosce dalla linea e dalla cucitura; se l'anello torna su sé stesso in più modi decide l'ordine lungo le linee, e se non basta le taglie non si annidano. Chi si annidava già non è toccato (PDF uguali byte per byte su 18 capi, con colletto, polsini 30, 55 e il massimo, volant su ogni linea che lo prende). Limite: un pezzo con due file di bottoni che comincia da un altro lato resta rifiutato.
  - **Limite:** una manica corta con il polsino è lunga come disegnata alla taglia del tocco; alle altre la cucitura sotto il braccio cambia fino a 16 mm, perché lì i corpi crescono in modo diverso.

**Incontri.**
- **Sormonta dei bottoni:** il listino va oltre il centro di `ℓ` ai due capi, come il cinturino (`BandPiece::past_both`); la vela finisce al centro. Un bottone in più in copertina.
- **Paramontura:** sullo scollo è esclusa (`FacingProblem::Collar`); nella UI sbieco, paramontura e colletto sono una scelta sola. La paramontura davanti dei bottoni resta la striscia sola, ripiegata e presa nel listino. Niente sbieco sullo scollo: `print_edging` salta l'anello.
- **Cerniera o centro «Aperto» davanti fino allo scollo:** accettati con `ℓ` = 0, capi a filo, gancetto consigliato in copertina. Apertura dietro o al fianco: `notFront`.
- **Davanti chiuso (piega o cucitura):** il tocco mette anche i bottoni da 12 con la strada di `engine/buttons.rs`, nello stesso passo di Annulla; la pastiglia lo dice prima del tocco. Se i bottoni non reggono: `buttons`, e niente cambia.
- **Volant sullo scollo:** `flounce`. Cinturino sulla stessa linea: vince il colletto (`BandProblem::Taken`). Scollo arricciato: accettato.
- **Polsino:** spacco dallo stesso bordo `slit` (D185), volant `flounce`; l'orlo del fondo manica diventa margine di 10.

**Ordine della manica** (`sewing_order`): la manica si chiude prima lungo le sue cuciture e si monta dopo quelle che chiudono il giro (spalla e fianco); se il giro è ancora aperto entra in piano, secondo le lettere, e si chiude dopo.

**Ordine delle cuciture che si incontrano** (`SeamTable::find_ends`): una cucitura che finisce su un'altra linea si fa prima di quella linea, quindi prima i fianchi del corpetto e quelli della gonna, poi la vita, poi il centro dietro che la attraversa.

**Rifiuti** (una frase accanto all'interruttore; mai un pezzo sbagliato).

| Chiave | English | Italiano |
| --- | --- | --- |
| `notFront` | A shirt collar opens at the centre front. Move the opening there, or use a facing. | Il colletto da camicia si apre al centro davanti. Sposta lì l'apertura, o usa la paramontura. |
| `buttons` | The front cannot take buttons here, so the collar has nowhere to open. | Qui il davanti non può avere i bottoni, e il colletto non avrebbe dove aprirsi. |
| `wide` | This neckline is too far from the neck: the collar would stand away. Trace the base of the neck, or use a facing. | Questo scollo è troppo lontano dal collo: il colletto resterebbe staccato. Ricalca la base del collo, o usa la paramontura. |
| `tight` | The neckline is tighter than the neck: draw it a little lower. | Lo scollo è più stretto del collo: disegnalo un po' più in basso. |
| `short` | Too short for a collar: at least 28 cm round. | Troppo corto per un colletto: almeno 28 cm di giro. |
| `flounce` | The flounce is sewn here already. | Qui è già cucito il volant. |
| `shape` | The collar cannot be cut for this neckline. | Per questo scollo il colletto non si può tagliare. |
| `noSeam` (polsino) | The hand does not pass and the sleeve seam is too short to leave open: widen the end of the sleeve. | La mano non passa e la cucitura della manica è troppo corta per restare aperta: allarga il fondo della manica. |
| `length` (polsino) | Too short for a cuff: at least 15 cm. | Troppo corto per un polsino: almeno 15 cm. |

`wide` e `tight` si leggono sul corpo neutro, quindi valgono uguali a ogni taglia: distanza dello scollo dall'anello `NeckBase` (`refs.rs:105`), in media oltre 20 mm o in un punto oltre 35; lunghezza sotto quella della base meno 8. Soglie da tarare in T4 sui 18 golden, con la tabella scritta prima del codice. Senza Specchio il colletto non si offre.

## 3. Addosso

**Disegnato, non simulato** (decisione 1): strisce del solo renderer che leggono le posizioni dai buffer del solutore, come cinturino e bottoni.
- **Costo sul solutore:** nessun vertice, nessun dispatch. `gpu/sim_abito_fall` resta dov'è (7,0–7,1 ms su 8). Su `gpu/main` attesi centesimi di ms su 6, come il cinturino: da misurare.
- **Se fosse simulato** (stima con il modello di `scene/worn_flounce.rs`, `3,6 ms + 0,64 ms × carico / 1000`, un vertice a contatto vale 2,5): listino e vela sono circa 35.000 mm², 210–260 vertici, +0,35–0,45 ms. `camicetta` ci starebbe; `abito-chemisier` alle taglie grandi supererebbe `LOAD_WANTED`, e una vela alta tre file non si può sgrossare.
- **Il costo però non è il motivo.** Mancano una piega stirata (la flessione ha riposo piatto, D175) e tre strati in 6 mm al collo con un reticolo da 15; i volant in piedi sugli scolli non si sono mai fermati puliti alla 44 e alla 54. Un colletto vero è rigido e stirato, non drappeggia: disegnarlo rigido su uno scollo simulato è più onesto che simularlo male.
- **Posa:** nessuna. Non cade: nasce al primo frame sullo scollo già posato e lo segue a ogni frame.
- **Listino:** dal bordo sale 30 mm lungo la pelle del collo, a 2 mm (`skin_at`, regola di D179 e non la verticale di D190: il pezzo è curvo e in alto deve stringere). Va oltre il centro di `ℓ`, capo destro di chi indossa sopra, bottone a metà altezza.
- **Linea di piega:** in cima al listino un mezzo tondo di raggio 1,5 volte lo spessore, non uno spigolo.
- **Vela:** scende fuori dal listino a uno spessore di distanza per la sua profondità in quel punto (`fall_at`). Passato lo scollo segue il telo (direzione dal bordo al vertice accanto, lisciata su 5 colonne), uno spessore sopra. Capi in sbieco dal centro alla punta.
- **Spessore:** quello del cinturino per tessuto (`fabric_look.rs`): due strati e tela adesiva.
- **Polsino:** la striscia del cinturino, ma lungo l'asse dell'anello (normale del suo piano, letta sulla GPU su 8 colonne) invece che in verticale; una testa per manica, bottone sulla sormonta.
- **Solutore:** scollo e fondo manica passano da bordo finito a cucitura, con rigidezza ×4 nella prima fila come le sormonte (`LAP_TIMES`): solo pesi dei cardini. Accendere o spegnere fa ricadere il capo una volta; trascinare l'altezza del polsino no.
- **Non si vede:** colletto sbottonato o alzato, vela che si muove tirando il capo, polsino che stringe. Va detto nella guida.

## 4. File, comando, carta, passi, interfaccia

**File** (decisione 2). Due `kind` nuovi nella lista `edges.bands`, per linea: `{"curve":4,"mm":45.0,"kind":"collar"}` e `{"curve":11,"mm":60.0,"kind":"cuff"}`. `mm` è la vela al centro dietro o l'altezza del polsino. I file di oggi restano uguali al byte; una versione vecchia rifiuta il file (`BandRepr` ha `deny_unknown_fields`); `FILE_SCHEMA` resta 1. Bottoni, apertura del polsino e pezzi sono derivati.

```rust
// crates/mou-pattern/src/collar.rs (T2)
pub const STAND_MM: f64 = 30.0; pub const STAND_RISE_MM: f64 = 15.0; pub const FRONT_ARC_MM: f64 = 120.0;
pub const FALL_DROP_MM: f64 = 20.0; pub const POINT_MM: f64 = 70.0; pub const POINT_OUT_MM: f64 = 15.0;
pub struct CollarInput<'a> { pub band: &'a BandPiece /* striscia dritta di `waistband` sullo scollo: S, ℓ, tacche */, pub fall_mm: f64, pub button_mm: Option<f64> }
pub enum CollarPart { Stand, Fall }   pub enum CollarError { Spec, Short, Shape }
pub fn collar(i: &CollarInput<'_>, out: &mut CollarPiece) -> Result<(), CollarError>;
impl CollarPiece { pub fn outline(&self, part: CollarPart, out: &mut PatternPiece); /* mezzo pezzo, edge 0 cucito, centro dietro sulla piega */
  pub fn notches(&self, part: CollarPart) -> &[CollarNotch]; pub fn top_mm(&self) -> f64; pub fn hole(&self) -> Option<[DVec2; 2]>;
  pub fn button(&self) -> Option<DVec2>; pub fn fall_at(&self, along_mm: f64) -> f64; }
// crates/mou-pattern/src/band.rs (T2):  pub const CUFF_OVERLAP_MM: f64 = 20.0;  impl BandSpec { pub fn cuff(height_mm: f64, opening: Option<BandCorner>) -> Self }
// crates/mou-core/src/{bands.rs,edit.rs,command.rs} (T1)
Bands::{collar, collars, cuff, cuffs}   validate_collar (40..=60)   validate_cuff (30..=100)
Edit::SetCollar { curve, mm: Option<f64> }   Edit::SetCuff { curve, mm: Option<f64> }   Command::SetCollar { curve, on: bool, gesture }  // mette anche i bottoni se servono
// crates/mou-core/src/update.rs (T1; campi assenti se vuoti)
PatternView { collarable, cuffable: Vec<CurveId>, collars: Vec<CollarView>, cuffs: Vec<CuffView>, collar_edges, cuff_edges: Vec<BandEdgeView> }
CollarView { curve, problem: Option<CollarProblem>, labels: [u32; 2], sewn_mm, lap_mm }   CollarChip { curve, adds_buttons: bool, problem }
CuffView { curve, height_mm, len_mm, opens_mm: Option<f64>, opens_seam: Option<u32>, pair: bool, problem: Option<CuffProblem>, label: u32 }
ExtraKind::{CollarStand, Collar, Cuff}   SewingStepKind::{Collar, Cuff}   FacingProblem::Collar   FlounceProblem::{Collar, Cuff}
// crates/mou-core/src/scene/{collars.rs (T4), worn_collar.rs (T7)}
CollarSet::{collars, parts, collared(ring), resolve, cut}   pub(crate) fn print_collars(&CollarSet) -> mou_io::pdf::Collars   // Collars::NONE
CollarColumn { at: [u32; 2], share: f32, inner: u32, along: f32, fall: f32, cap: f32 }   CollarHead { columns: [u32; 2], stand_mm: f32, lap_mm: f32, button: f32, right_above: f32 }
```

**Com'è nel codice dopo T1** (dove il piano e il codice non andavano d'accordo vale questo):
- `addsButtons` si deve sapere *prima* del tocco, quindi non sta in `CollarView` ma in `InteractionView.collar: CollarChip { curve, addsButtons, problem, zipMm }`, come `FlounceChip`: calcolato per la sola linea selezionata, assente finché il colletto è sul cartamodello.
- `PatternView` ha anche `collarEdges` e `cuffEdges` (`BandEdgeView`, come `facingEdges`): senza, la UI non riconosce il colletto da un'altra linea dello stesso scollo. `CuffView.opensSeam` dice quale cucitura resta aperta.
- Motivi in più, per stati che si raggiungono: colletto `notNeckline`, `taken`, `closed` (bottoni tolti dopo il colletto); polsino `notSleeve`, `taken`, `slit`, `flounce`; volant `cuff`.
- `Edit::SetCollar` dalla UI è `malformed`: si passa da `Command::SetCollar`, che non chiude il gesto (la UI manda `endGesture`), così «Paramontura → Colletto» è un passo solo. Anche `Edit::SetCuff`: solo `Command::SetCuff` muove il fondo della manica.
- Stampa: `mou_io::pdf::Collars` in `PrintMeta` e `NestedSizes`, i due pezzi (listino, vela) tra quelli della patta e i cinturini, lettere dopo la patta e prima del volant. Il polsino è un `Band` con `cuff: Some(CuffNote)`: stesse strisce, tacche e annidato; i suoi rifiuti in `Bands::refused_cuffs`. Chi legge `Bands` pensando «cinturino» deve guardare `cuff` (`pdf/lap.rs`, `piece_list`).
- Nomi in `mou_io::lang::DerivedPiece::{CollarStand, Collar, Cuff}`.

**Com'è l'interfaccia dopo T6.**
- `ui/collarLogic.ts` (stati, frasi, comandi di un tocco), `ui/CollarRow.tsx` (la scelta), `ui/CuffRow.tsx` (il polsino, con la vista di `BandRow`). Senza `collarable`, `collars`, `cuffable` e `cuffs` non si vede niente e la paramontura ha il suo interruttore di prima.
- «Colletto» si può toccare solo se `InteractionView.collar` parla della linea selezionata (`curve` uguale) con `problem: null`: T4 lo deve dare anche con la paramontura accesa, altrimenti il tasto resta grigio senza un motivo.
- Un colletto che non si può mettere resta grigio al suo posto. Con lo sbieco il motivo è già scritto; con la paramontura lo dice un tocco.
- Un tocco manda insieme `setFacing: null`, `setCollar` e `endGesture`. T4 deve quindi rispondere di un colletto sullo scollo *senza* la paramontura che ha.
- `?tavolo=finto&camicia=1` mostra tutto senza il nucleo (`&colletto=<motivo>`, `&davanti=aperto`, `&polsino=aperto|<motivo>`).
- `e2e/collar.spec.ts` e `e2e/cuff.spec.ts` provano tutto anche con il nucleo vero (da T4).

**Com'è la scena dopo T4.**
- `scene/collars.rs`: `CollarSet` (`collars()`, `held()`, `collared(ring)`, `parts()`), trovato in `find_bands` prima di cinturini, paramonture e volant, tagliato dopo le sormonte. `GarmentCollar` ha già quello che serve a T7: `ring`, `edges`, `sewn_mm`, `lap_mm`, `button_mm`, `piece` (con `fall_at`).
- Soglie `wide` (20 mm in media, 35 in un punto) e `tight` (8 mm meno della base: erano 5, ma la base del collo ricalcata è fino a 6,7 mm più corta, `tests/traced_dress.rs`) confermate dalla tabella, sul corpo neutro, base del collo 379,3 mm:

| Bordo | Lungo | Distanza media | Massima |
| --- | --- | --- | --- |
| Scolli di `abito`, `abito-chemisier`, `abito-volant` | 377,9 | 0,4 | 1,4 |
| Scolli di `abito-lungo`, `camicetta`, `corpetto-manica`, `corpetto-manica-lunga`, `tuta` | 378,7 | 0,5 | 1,6 |
| Scollo di `corpetto-piega` | 377,6 | 0,4 | 1,5 |
| Bordo alto di `abito-monospalla` | 754,8 | 91,5 | 167,4 |
| Giri manica | 354–355 | 143,0 | 163,4 |
| Vite | 653,0 | 314 | 317 |

  Aperto di 10–12 gradi attorno al petto lo scollo diventa `wide`; chiuso di 1,4 è `tight` (`tests/collar_golden.rs`).
- ℓ è la testa della sormonta come viene tagliata (15,0–15,1 mm con bottoni da 12), non quella nominale: il listino finisce a filo del davanti. Oltre 30 mm la striscia non va: con bottoni da 30 (testa 30,8) 0,8 mm per parte si assorbono cucendo.
- Il bottone del listino è come quelli del davanti fino a 20 mm; con bottoni più grandi è suo, da 20, e la copertina lo dice e non lo conta con gli altri.
- Un'apertura dietro scelta dall'utente rifiuta il colletto (`notFront`); quella trovata da sola no, perché con i bottoni davanti non serve più.
- Il tocco prova prima i bottoni sul davanti cucito. Una cucitura al centro si raddrizza solo quando i bottoni ci sono: se alla fine il davanti non li prende, il passo si annulla da solo e il tasto dice perché (`take_back_collar`).

**Carta.**
- «Collar stand / Listino» e «Collar / Colletto»: mezzo pezzo con il centro dietro sulla piega, «cut 2 on the fold + 1 interfacing», drittofilo lungo la piega. Entrano in un A4 fino alla 54 (da provare).
- Due lettere dopo quelle delle cuciture: scollo–listino e listino–vela. Tacche con il loro nome (centro davanti, spalla, centro dietro). Asola e croce sul listino.
- «Cuff / Polsino, cut 2 + interfacing», linea di piega, lettera; cerchietto «cuff opening 8 cm» sulla cucitura della manica. In copertina: bottoni contati (colletto +1, polsini +2), tela adesiva, gancetto se a filo.
- Annidato: listino e vela allineati sui capi davanti, che coincidono; una riga di piega per taglia. Polsino come il cinturino (D189).

**Passi** (`SewingStepKind::Collar` dopo spalle e `Lap`, prima dell'orlo; `Cuff` dopo la cucitura della manica; `Buttons` ultimo). Stesse frasi nell'app e nel PDF (`sewing_same.rs`).
1. Fuse the interfacing to one collar and one stand. / Stira la tela adesiva su un colletto e su un listino.
2. Collar: right sides together, sew the two ends and the outer edge at 1 cm; trim to 5 mm, cut the corners, turn, press. / Colletto: diritto contro diritto, cuci i due capi e il bordo esterno a 1 cm; rifila a 5 mm, taglia gli angoli, rivolta, stira.
3. Put the collar between the two stands, notch on notch; sew the top edge from end to end, round the ends, stopping 1 cm from the bottom; trim, snip the curves, turn. / Metti il colletto tra i due listini, tacca su tacca; cuci il bordo alto da un capo all'altro, girando ai capi, fino a 1 cm dal fondo; rifila, intaglia le curve, rivolta.
4. Fold the front facings in. Pin the interfaced stand to the neckline, right sides together, ends flush with the front edges, notches on centre back, shoulders and centre front; sew at 1 cm, trim, press up. / Ripiega le paramonture davanti. Appunta il listino con la tela allo scollo, diritto contro diritto, capi a filo dei bordi davanti, tacche su centro dietro, spalle e centro davanti; cuci a 1 cm, rifila, stira verso l'alto.
5. Fold 1 cm under on the other stand so that it just covers the seam; stitch 2 mm from the edge all round the stand. / Piega 1 cm dell'altro listino in modo che copra appena la cucitura; impuntura a 2 mm tutto intorno al listino.
6. One buttonhole along the stand on the wearer's right, its button on the left. / Un'asola lungo il listino a destra di chi indossa, il bottone a sinistra.
7. Sleeve seam: sew down to the circle, 8 cm from the bottom; press the margins open and stitch them down round the opening. / Cucitura della manica: cuci fino al cerchietto, a 8 cm dal fondo; stira i margini aperti e fermali con un'impuntura attorno all'apertura. (Solo se si apre.)
8. Fuse the interfacing to half the cuff; fold it lengthwise, right sides together, sew the two ends, turn, press. A closed cuff is joined in a ring first. / Stira la tela adesiva su metà polsino; piegalo per il lungo, diritto contro diritto, cuci i due capi, rivolta, stira. Un polsino chiuso si unisce prima ad anello.
9. Pin one edge of the cuff to the sleeve: one end flush with the front edge of the opening (the step names its piece, on a sleeve in two), the other 2 cm past the back edge; sew at 1 cm, fold the other edge under and stitch it over the seam. / Appunta un bordo del polsino alla manica: un capo a filo del bordo davanti dell'apertura (il passo dice di quale pezzo, se la manica è in due), l'altro 2 cm oltre quello dietro; cuci a 1 cm, piega l'altro bordo e fermalo sulla cucitura.
10. Buttonhole on the flush end, button on the 2 cm that go under. / Asola sul capo a filo, bottone sui 2 cm che vanno sotto.

**Interfaccia.**
- Scollo, sul corpo o sul tavolo: una scelta sola, «Bias · Facing · Collar» («Sbieco · Paramontura · Colletto»). Un tocco: i due pezzi sono sul tavolo al primo aggiornamento e il colletto è addosso. Nessuna maniglia.
- Se il davanti è chiuso la pastiglia dice «Collar · adds buttons at the front» prima del tocco. Un Annulla toglie colletto e bottoni.
- **Un tocco su Colletto non rende mai impossibile infilare un capo che si infilava.** Prima del tocco si prova il verdetto con i bottoni al posto dell'apertura trovata da sola; dopo, a tavolo calcolato, si riguarda e il tocco che ha sbagliato si ritira. È il caso della `tuta`: i bottoni si fermano al cavallo e in vita restano 785 mm su 980 (taglia 44). La pastiglia rifiuta (`shutOut`) e, solo se una cerniera davanti fa davvero entrare, la offre con la misura (`zipMm`, un passo di 10 mm in più del minimo perché basti a tutte le taglie; `Command::SetFrontZip`: cuce il davanti e mette la cerniera, un Annulla); poi il colletto ci sta, a filo. Provato sulle nove taglie; il verdetto è controllato su tutti i capi con scollo in `collar_buttons.rs`.
- **Lo stesso per Cerniera e Patta** (`scene/pattern/way_in.rs`). Una cerniera scelta prende il posto dell'apertura trovata da sola: se con quella il capo non si infila più, va giù senza patta, poi lunga quanto serve (passi di 10 mm, fino a 800, uno in più del minimo), e se nemmeno così la pastiglia rifiuta (`ClosureProblem::ShutOut`) e dice dove il capo si apre adesso (`ClosureChip.opens`): messa prima una cerniera lì, questa ci sta. La patta non è offerta dove chiuderebbe fuori. `tuta`: com'è il davanti è sulla piega sopra la vita e il tocco è rifiutato; cucito tutto, la cerniera va giù senza patta quanto serve, alle nove taglie. Pantaloni: patta di 160 come prima. Il fianco dei vestiti e l'orlo dei pantaloni, che da soli chiudevano fuori, ora sono rifiutati con quel rimedio (`zip_way_in.rs`).
- **Dove due regole si contraddicono vince quella che protegge chi indossa.** La cerniera nella cucitura di un volant diceva "toglie il volant" e si metteva; se chiude fuori è rifiutata, e dice che cosa toglie solo dopo la cerniera che le fa posto. La cerniera offerta al posto del colletto (`SetFrontZip`) dice anche lei che cosa toglie (`TapLosses.frontZip`).
- Fondo manica: interruttore «Cuff / Polsino» e il cursore del cinturino, 3–10 cm. Sotto, una frase: «closed» oppure «opens 8 cm on the seam, 1 button», e «The sleeve still ends where you drew it.» / «La manica finisce dove l'hai disegnata.»; all'altezza massima anche «It goes no deeper: the sleeve above is too short.» / «Più alto non ci sta: sopra, la manica è troppo corta.» Senza posto l'interruttore è spento e la frase dice perché.
- Nessuna finestra, nessuna geometria nella UI; tipi generati.

## 5. Task

| # | Task | Dopo |
| --- | --- | --- |
| T1 | Dato, comandi, viste e tipi di stampa vuoti | — |
| T2 | Geometria di listino, vela e polsino | — |
| T3 | Polsino nella scena, apertura, «ci si entra?» | T1 |
| T4 | Colletto nella scena | T1, T2, T3 |
| T5 | PDF e frasi nelle due lingue | T1 |
| T6 | Interfaccia | T1 |
| T7 | Addosso: dati e renderer | T4 |
| T8 | Shader di colletto e polsino | T7 (tipi) |
| T9 | Golden, esempi, prova in tela | T5, T7 |
| T10 | Revisione | tutti |

**In parallelo.** T1 e T2 subito (nessun file in comune). Al commit di T1: T3, T5 e T6 insieme. T4 quando T2 e T3 sono chiusi: `scene/pattern.rs` lo tocca un task alla volta, prima T3 poi T4. T8 parte al primo commit di T7, che fissa i tipi. I due task del geometra non girano mai insieme.

- **T1** — `crates/mou-core/src/{bands.rs,edit.rs,command.rs,update.rs,engine.rs,engine/zip.rs}`, scheletri di `scene/collars.rs` e `crates/mou-io/src/pdf/collar.rs`, typegen. Test: file di oggi uguali al byte (`file_json.rs`, `edges_model.rs`, `file_forever`); una copia congelata del `BandRepr` di oggi rifiuta `collar` e `cuff`; ordine `(curve, kind)`; 39,9, 60,1, 29,9, 100,1 e NaN rifiutati; Annulla e Ripeti ridanno i byte.
- **T2** — `crates/mou-pattern/src/collar.rs` (nuovo), `band.rs`, `lib.rs`, `tests/collar_props.rs`, `benches/benches/pattern_real.rs`, `benches/budgets.json` (`pattern/collar` 0,05 ms). Test (proptest: `S` 280–700, `ℓ` 0–30, tacche a caso): le tre uguaglianze a 0,01 mm; tacche alla stessa frazione; contorni semplici; primi 120 mm uguali al bit per due `S`; `fall_at ≥ h + 10` ovunque; tabella a mano per le nove taglie di `camicetta`; zero allocazioni.
- **T3** — `scene/{bands.rs,entry.rs,closures.rs,pattern.rs,nest.rs}`, `engine.rs`; test `cuffs.rs`, `cuff_entry.rs`, `cuffs_no_alloc.rs`. `entry.rs` espone gli anelli dei fondi manica e riceve l'apertura (`EntryOpenings::push`). Test: nove taglie di `camicetta` (chiuso), manica lunga arricciata (aperto), `abito-lungo` (cucitura dietro); `entry_golden` invariato senza polsino; nessun «no» dove a mano la mano passa; apertura su tutte e due le maniche; senza polsini byte uguali; `scene/band_drag` entro 1 ms.
- **T4** — `scene/collars.rs`, `engine/collar.rs` (nuovo), agganci in `scene/{pattern.rs,facings.rs,flounces.rs,nest.rs,zips.rs}`. Prima del codice la tabella `wide`/`tight` dei 18 golden (`tests/collar_golden.rs`). Test `collars.rs`, `collar_facing.rs`, `collar_buttons.rs`, `collar_nest.rs`, `collars_no_alloc.rs`: uguaglianze a 0,01 mm contro anello e sormonta; paramontura davanti non fusa; un caso per ogni rifiuto; il tocco che mette i bottoni è un solo Annulla; annidato 38–54; `scene/collars_camicetta` entro 0,3 ms, `scene/pattern_update` entro 16.
- **T5** — `crates/mou-io/src/pdf/{collar.rs,band.rs,lap.rs}`, `pdf.rs`, `lang.rs`. Test `collar_pdf.rs`, `collar_pdf_en.rs`, `cuff_pdf.rs`, `sewing_same.rs`: scritte, copie, lettere, tacche, asola, passi e loro ordine nelle due lingue, bottoni contati; con `Collars::NONE` byte uguali; `MOU_COLLAR_OUT` scrive in `out/prove/M10/`.
- **T6** — `apps/web/src/ui/{CollarRow.tsx,collarLogic.ts,collar.test.ts}` nuovi, `ui/{FacingRow.tsx,BandRow.tsx,bandLogic.ts,ExtraPiece.tsx,PatternPiece.tsx,LinesBar.tsx}`, `strings.ts`, `core/fakeClient.ts`, `e2e/{collar,cuff}.spec.ts`. Test: pezzi sul tavolo al primo aggiornamento; una frase per ogni chiave, nelle due lingue; un Annulla per gesto; desktop e telefono.
- **T7** — `scene/{worn_collar.rs,worn_band.rs,drape.rs,trim.rs}`, `crates/mou-render/src/{collar.rs,band.rs}`, `app.rs`. Test `worn_collar.rs`, `worn_cuff.rs`, `app_cloth_no_alloc.rs`: trascinare l'altezza del polsino non ricostruisce il capo; accendere e spegnere sì, una volta; `camicetta` e `abito-chemisier` a 38, 44 e 54 fermi con zero incroci.
- **T8** — `crates/mou-render/src/shaders/{collar.wgsl,band.wgsl}`. Test `collar_shape.rs` (lo shader in un calcolo, come `band_shape.rs`), `collar_pixels.rs`, `cuff_pixels.rs`, a 38, 46 e 54: listino ad almeno 1 mm dalla pelle e in alto non più largo dello scollo; vela tra 0,5 e 3 mm dal telo, 10 mm almeno oltre la cucitura al centro dietro; polsino lungo l'asse della manica entro 5°; `gpu/main` entro 6 ms.
- **T9** — golden nuovo `tests/golden/camicia` (manica lunga arricciata al polso, bottoni, colletto, polsino aperto); `esempio.json` accanto a `camicetta` e `abito-chemisier`; `crates/mou-core/examples/make_golden.rs`, `apps/web/src/core/examples.ts`, `examples_closed.rs`; PDF in `out/prove/M10/`; `docs/prova-tela.md`; riga in `docs/PROGRESS.md`; decisioni da D214.
- **T10** — tre domande al revisore: lato dell'asola e verso dei pezzi; ordine dei passi rispetto a spalle, paramonture e maniche; che cosa succede nell'annidato quando il polsino si apre solo ad alcune taglie.

## 6. Decisioni dell'utente (senza risposta si parte con il consiglio)

1. **Addosso: disegnato o simulato.** Consiglio: disegnato, come cinturino e bottoni. Non costa niente al solutore e non promette un drappeggio che un colletto stirato non ha. Simularlo è un lavoro a parte, con una sonda di 90 minuti come quella del volant prima di decidere.
2. **Nel file: `kind:"collar"` e `kind:"cuff"`, ognuno con i suoi millimetri.** Consiglio: sì, da subito con la misura, così un cursore futuro non chiede un altro formato. Una versione vecchia rifiuta il file. Costoso da cambiare dopo: finché non risponde resta sul branch di lavoro.
3. **Apertura del polsino: nella cucitura della manica, oppure fessino vero a un quarto dietro.** Consiglio: nella cucitura. Si cuce senza pezzi in più e senza tagliare in mezzo alla manica; su una manica in un pezzo il bottone cade verso l'interno del polso. Il fessino vero viene dopo.

Scelte prese qui, reversibili, da annotare in `docs/DECISIONS.md`: colletto con listino per primo; misure fisse; mezzo pezzo sulla piega; il polsino fa salire la linea della sua altezza; i bottoni messi dal tocco del colletto.

## Rischi

- **Colletto largo.** Con 10 mm di agio lo scollo di `camicetta` è 412–431 mm: il listino sta circa 8 mm staccato dal collo. È una camicia comoda, ma la soglia di `wide` va tarata guardando le immagini.
- **Mento e nuca.** Il listino segue la pelle del collo: dove il collo è corto o il mento vicino, il campo può spingerlo in fuori (D190 nasce da un caso simile).
- **Il tocco che mette i bottoni** cambia il davanti da uno sulla piega a due pezzi. Lo coprono la frase prima del tocco e un solo Annulla.
- **Il polsino fa salire la linea:** la manica finita resta lunga come disegnata. Costo: il tocco e il rilascio del cursore ritagliano la manica (11 ms) e rifanno il capo indossato, una volta.
- **Annidato:** un polsino che si apre solo ad alcune taglie raddoppia le righe in copertina.
- **`scene/pattern.rs`** è il punto di scontro: due task in fila, mai insieme.
- **Rigidità del disegno:** tirando il capo, il colletto segue lo scollo ma non si piega (i dischi dei bottoni arrivano a 4,5 mm dal telo nello stesso caso).

## Che cosa tagliare per primo

1. Il colletto a filo senza bottoni (cerniera o centro aperto davanti): diventa `notFront`. 2. I bottoni messi dal tocco: resta il rifiuto, con il pulsante «Add buttons». 3. Il cursore dell'altezza del polsino: resta 60 mm, `mm` è già nel file. 4. Il polsino addosso: resta sulla carta, e la guida lo dice.
Non si tagliano mai: lunghezze uguali e tacche, lato dell'asola, ordine dei passi, rifiuto della versione vecchia, apertura quando la mano non passa.

## Non verificato

- I vertici di `camicetta` (circa 2.200) e i tempi del §3: stime dal modello di `worn_flounce.rs`, non misure.
- Che `band.wgsl` regga un anello non orizzontale: oggi `up` è solo verticale.
- Che listino e vela a metà entrino in un A4 alla 54; che `fabric_need` tratti bene i pezzi sulla piega in più.
- Le misure di Aldrich e l'altezza del polsino: nessuna fonte in rete.

## Verificato in T2

- `waistband` accetta lo scollo con la sormonta ai due capi: `camicetta` e `abito-chemisier`, nove taglie, tacche su spalle e centro dietro. `ℓ` misurata 15,05–15,10 mm con `e` = 15.
- Capo alto della sormonta: `strip[turns[0]..=turns[1]]` se `GarmentLap::downward`, altrimenti `strip[turns[2]..]`.
- Con `ℓ` = 0 `waistband` dà comunque 30 mm di sormonta a un capo solo (il cinturino): `collar` non li legge, e `S` è `ring_mm + 2ℓ`, non `len_mm()`.
- `ℓ` sopra 30 è rifiutata da `waistband` (`Spec`); il bottone del listino è al più 20 mm (`COLLAR_BUTTON_MAX_MM`), quello del davanti arriva a 30 (vedi «Com'è la scena dopo T4»).
- Il cinturino resta 20–80 mm con 30 di sormonta; il polsino ha i suoi limiti (`BandSpec::cuff`). Il capo che va sotto è a sinistra sul braccio sinistro e a destra sull'altro, per una cucitura sotto il braccio; per una cucitura altrove lo dice T3 (`overlap_left`).
- Listino e vela a metà con i margini stanno in un A4 alla 54.

## Fonti

- [Fabrics-store, «How To Draft And Sew A Shirt Collar»](https://blog.fabrics-store.com/?p=10832): listino 2,5 cm, vela 4,5 cm, risalita 2 cm, punta 7,5 cm, margini 1 cm.
- [Minerva Patterns, «Creating a collar pattern»](https://minervapatterns.com/blog/creating-a-collar-pattern-types-and-drafting-principles): listino 2,5–4 cm, risalita 1–1,5 cm, vela più larga di 0,5–1 cm, tre lunghezze che devono combaciare.
- [Minerva Patterns, «Types of shirt cuffs and plackets»](https://minervapatterns.com/blog/types-of-shirt-cuffs-and-plackets): polsino = polso + agio + sormonta; sbieco continuo 7–10 cm, torre 12–15 cm.
- [Fabrics-store, «How To Draft And Sew A Sleeve Placket With Cuff»](https://blog.fabrics-store.com/?p=11353): fessino 2 × 12,5 cm, polsino d'esempio 3,8 cm.
- [Sewguide, «Sleeve plackets»](https://sewguide.com/stitch-sleeve-plackets/): apertura lasciata nella cucitura, 3 pollici, adatta a chi comincia.
