# Abbottonatura al centro: piano di lavoro (dopo D194 e D195)

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

R = la radice del repository. Letti: D194–D196, `R/crates/mou-core/src/{pieces.rs,scene/pattern.rs,scene/facings.rs,scene/entry.rs,scene/trim.rs}`, `R/crates/mou-pattern/src/{outline.rs,rings.rs,allowance.rs}`, `R/crates/mou-sim/src/{sew.rs,mesh.rs}`. Nessuna richiesta contraddice `R/CLAUDE.md`.

## Decisioni che servono dall'utente
1. **Addosso, prima versione: disegnata, non simulata.** Il capo resta chiuso sulla linea del centro e cade come oggi; sopra si disegnano i bottoni e il bordo del lato che sormonta. I due strati veri chiedono maglia allargata, contatto tela–tela su 15 mm (dove è nato il tremolio di D184) e punti fermi ai bottoni: una milestone a parte. Raccomando: disegnata.
2. **Paramontura staccata, non ripiegata tutt'uno.** Staccata riusa i binari di D194, va bene per abiti e giacche, e si fonde con la paramontura dello scollo in un pezzo solo («Paramontura davanti»). La ripiegata, da camicia, viene dopo: è lo stesso pezzo disegnato attaccato al bordo. Raccomando: staccata.
3. **Nel file, da subito, il diametro del bottone.** La voce di `edges.centres` diventa `{piece, curve, kind:"buttons", mm:12}`, con tre misure nella UI (10 camicia, 15 abito, 22 giacca). Aggiungerlo dopo sarebbe un secondo cambio di formato. Numero e posto dei bottoni si calcolano e non si salvano. Raccomando: sì; il formato resta sul branch fino al suo sì a `main`.

## La parte difficile: il bordo del centro non si sposta
- **Idea**: il contorno del pezzo resta al centro (CF o CB), cioè la linea su cui i due lati si incontrano addosso e su cui stanno asole e bottoni. La sormonta è una striscia oltre quella linea, data a parte.
- **Che cosa non cambia**: contorni, anelli, tabella delle cuciture, maglia della simulazione e misure dei golden restano «come indossato» (scollo e vita da centro a centro), senza toccare chi li legge.
- **Forma della sormonta**: l'immagine speculare, rispetto alla linea del centro, dei primi `e` mm del pezzo stesso. Sotto o sopra c'è l'altro davanti, che è il suo gemello, quindi scollo e orlo combaciano per costruzione, anche se lo scollo non arriva a 90°.
- **Linea di taglio**: `taglio = taglio₀ ∪ specchio(taglio₀ ∩ striscia(e + m))`, dove `taglio₀` è quella di oggi con margine 0 sul centro. Margine dello scollo e orlo ripiegato della sormonta vengono dalla stessa regola.
- **Centro dritto**: un centro abbottonato si appiattisce come una piega (`FlatShape::straight`) e si taglia due volte, come un centro cucito. Per tutti gli altri lettori è `OutlineCentre::Open`.
- **«Ci si entra?»**: un centro `Open` è già un'apertura (`push_open_centres`), fino all'orlo o fino alla vita, e `find_opening` (D116) già non propone niente se c'è un centro aperto. Va solo provato, non scritto.
- **Chi cambia davvero**: linea di taglio, scatola sul tavolo, fogli, tela, paramontura, cinturino, PDF, disegno addosso.

## Scelte
1. **Dato**: variante `buttons` di `CentreKind` con `mm` intero 8–30, dentro `Edit::SetEdgeCentre` che c'è già (nessun comando di documento nuovo, Annulla gratis). Una versione vecchia non conosce la variante e rifiuta il file; i file di oggi restano uguali al byte.
2. **Solo con lo Specchio acceso**: i centri esistono solo lì. I due davanti sono sempre una coppia, quindi la paramontura è «tagliare 2» ed è già la propria immagine: il difetto di verso di D194 (9) non può ripetersi.
3. **Un tocco**: `Command::SetButtons { curve, mm, gesture }` mette `buttons` su tutti i pezzi che toccano quel centro, in un passo di Annulla. Poi un pezzo solo si può rimettere cucito o sulla piega («bottoni fino alla vita»): in fondo le due sormonte si sovrappongono e le prende la cucitura di vita.
4. **Misure**: sormonta `e = max(15, Ø)`, paramontura larga `e + 45`, margine del bordo 10 mm.
5. **Bottoni**: sulla catena dei centri abbottonati, dall'alto. Il primo a Ø/2 + 10 dallo scollo; uno all'altezza del seno; l'ultimo a 100 mm dall'orlo finito se è sotto i fianchi, altrimenti a Ø/2 + 15 dall'orlo o dalla cucitura dove la catena finisce; gli altri a passo uguale sopra il seno e a passo uguale sotto, al più 90 mm (110 per Ø > 15); mai a meno di 15 mm da una cucitura che attraversa. Meno di due: `short`.
6. **Asole**: orizzontali, da 3 mm oltre il centro verso il bordo, lunghe Ø + 3. Sul pezzo si disegnano asola e croce del bottone alla stessa altezza: «asole sul lato destro di chi indossa, bottoni sul sinistro».
7. **Paramontura**: striscia della sormonta più 45 mm di pezzo, dall'alto all'orlo. Ogni paramontura D194 che finisce a quel centro (scollo, vita di una gonna) non ha più il capo ripiegato: la sua parte davanti si taglia sulla retta a 45 mm dal centro e si incolla alla striscia, un pezzo solo fino alla spalla. Con una pince più vicina la paramontura si ferma 3 mm prima, e va almeno 8 mm oltre `e`: sotto, `shape`.
8. **Cinturino** su un bordo con centro abbottonato: sporge di `e` a ogni capo (oggi 30 mm da un capo solo), con asola e bottone sul centro.
9. **Rifiuti**: cerniera o spacco sullo stesso centro (`ClosureProblem::Buttons`); centro non dritto dopo un'apertura a ventaglio (`bent`); striscia in più pezzi o pince entro `e` dal centro (`shape`). Tasche (D195) e cerniere al fianco non cambiano.
10. **Annidato**: i pezzi si annidano come oggi, la paramontura come quelle di D194. Asole e bottoni si disegnano alla taglia più grande; se il numero cambia la copertina lo dice per gruppi di taglie («primo e ultimo come segnato, gli altri a distanza uguale»).
11. **Addosso**: dischi dei bottoni sul centro e bordo del lato sopra a `e` dal centro, entrambi ancorati ai vertici del bordo e letti dalla GPU (come il bottone del cinturino, D179). Il centro è più rigido (×4, quattro strati) nei pesi dei cardini di D175. Non si vedono lo strato sotto, il capo sbottonato e lo spessore doppio.

## Interfacce (T1 le mette vuote nel primo commit)
```rust
// R/crates/mou-core/src/pieces.rs, command.rs
CentreKind::Buttons { mm: u8 }   // JSON {"piece":1,"curve":…,"kind":"buttons","mm":12}; pub const BUTTON_MIN_MM: u8 = 8; MAX 30
Command::SetButtons { curve: CurveId, mm: Option<u8>, gesture: GestureId }
// R/crates/mou-pattern/src/lap.rs   (T2)
pub fn lap_mm(button_mm: f64) -> f64;   pub const LAP_FACING_IN_MM: f64 = 45.0;   pub const LAP_MARGIN_MM: f64 = 10.0;
pub struct LapInput<'a> { pub outline: &'a PatternPiece, pub cut: &'a CutLine /* margine 0 sul centro */, pub edge: u32, pub lap_mm: f64 }
pub struct Lap { pub strip: Vec<DVec2> /* chiusa: centro, alto, bordo, basso */, pub edge: [DVec2; 2], pub cut: CutLine }
pub fn lap(i: &LapInput<'_>, ws: &mut LapWorkspace, out: &mut Lap) -> Result<(), LapError>;   // LapError { Bent, Shape }
pub struct FacingJoin<'a> { pub part: &'a PatternPiece /* parte D194 */, pub top: bool }
pub fn front_facing(i: &LapInput<'_>, lap: &Lap, joins: &[FacingJoin<'_>], ws: &mut LapWorkspace, out: &mut PatternPiece) -> Result<(), LapError>;
pub struct ButtonSpec { pub mm: f64, pub bust_at_mm: Option<f64>, pub to_hem: bool, pub seams_at_mm: &'static [f64] /* in realtà &'a */ }
pub fn buttons(chain_mm: f64, spec: &ButtonSpec, out: &mut Vec<f64>) -> Result<(), LapError>;   // mm dal capo alto della catena
// R/crates/mou-core/src/scene/laps.rs   (T3)
impl LapSet { pub fn laps(&self) -> &[GarmentLap]; pub fn lap_at(&self, piece: u32, edge: u32) -> Option<f64>; pub fn parts(&self) -> &[LapFacingCut]; pub fn merged(&self, facing: u32, part: u32) -> bool; }
pub struct GarmentLap { pub piece: u32, pub edge: u32, pub side: CentreSide, pub button_mm: f64, pub lap: Lap, pub buttons_mm: Vec<f64>, pub problem: Option<LapProblem>, pub label: u32 }
PatternScene::laps() -> &LapSet;   pub(crate) fn print_laps(set: &LapSet) -> mou_io::pdf::Laps;
// R/crates/mou-core/src/update.rs   (campi assenti se vuoti)
PatternView { laps: Vec<LapView> }   LapView { piece, edge, lap_mm, button_mm, strip: Span, holes: Span, buttons: Span, problem: Option<LapProblem>, label: u32 }
pub enum LapProblem { Short, Bent, Shape, Closure }   ExtraKind::FrontFacing   SewingStepKind::{Lap, Buttons}   ClosureProblem::Buttons   BandProblem: nessuno nuovo
// R/crates/mou-io/src/pdf/lap.rs   (tipi T1, corpo T5): elenco = capo, paramonture (D194 e davanti), sacchi, cinturini
pub struct Laps { pub laps: Vec<LapNote> }   // Laps::NONE; PrintMeta.laps; NestedSizes.laps
// R/crates/mou-core/src/scene/worn_buttons.rs, R/crates/mou-render/src/buttons.rs   (T7, T8)
pub struct ButtonAnchor { pub v: [u32; 3], pub w: [f32; 2], pub radius_mm: f32 }   DrapeScene::buttons() -> &[ButtonAnchor];   Sewn::Lap { over: bool }
```

## Task
**T1. Dato e impalcatura** — `core`.
- File: `R/crates/mou-core/src/{pieces.rs,command.rs,edit.rs,update.rs,engine.rs,scene/pattern.rs (solo `outline_kind` e la chiave `straight`),scene/mod.rs}`, scheletri di `scene/laps.rs`, `R/crates/mou-io/src/pdf/lap.rs`, typegen.
- Accettazione: i file di oggi fanno il giro uguali al byte; una copia congelata del `CentreKind` di oggi rifiuta `buttons`; `mm` 7 e 31 rifiutati; Annulla ridà gli stessi byte; il contorno di un pezzo con `buttons` è uguale bit per bit a quello dello stesso pezzo sulla piega; anelli, cuciture e `Entry` uguali a quelli con `open`.

**T2. Sormonta, paramontura, bottoni** — `geometra`. Parte con T1.
- File: `R/crates/mou-pattern/src/lap.rs` (nuovo), riga in `lib.rs`, `R/crates/mou-pattern/tests/lap_props.rs`, `R/benches/benches/pattern_real.rs`.
- Accettazione (proptest: centro dritto in ogni direzione, scolli tondi, a V e quadri, orlo dritto o allungato): la striscia specchiata di nuovo coincide con il pezzo entro 1e-9 mm; `cut` è semplice (`orient2d`) e la sua area è quella di `taglio₀` più quella della parte specchiata entro 0,01 mm²; bordo della paramontura lungo come `Lap::edge` entro 0,01 mm; con un `FacingJoin` il bordo cucito è scollo più bordo senza salti e il capo di spalla resta quello di D194; bottoni: regole della scelta 5 su 10.000 casi, sempre simmetrici attorno al seno quando c'è; zero allocazioni a buffer cresciuti; `pattern/lap` ≤ 0,1 ms.

**T3. Tavolo, taglio, fogli, tela, passi** — `core`. Dopo T1; T2 si collega quando arriva.
- File: `R/crates/mou-core/src/scene/{laps.rs,pattern.rs}`, `engine.rs` (`SetButtons`); test `R/crates/mou-core/tests/{laps.rs,laps_no_alloc.rs,lap_entry.rs}`.
- Accettazione: senza bottoni vista, PDF e golden uguali al byte; con i bottoni la linea di taglio dei due davanti, sovrapposti centro su centro, coincide nella sormonta entro 0,01 mm; `Entry` dà `Undone(Front)` con il centro aperto fino all'orlo e un'apertura lunga quanto il centro se finisce in vita; nessuna apertura D116; passo `Lap` dopo spalle e prima dell'orlo, `Buttons` ultimo; la tela cresce; a riposo zero blocchi; `scene/laps_abito` ≤ 0,3 ms, `scene/pattern_update` entro 16 ms.

**T4. Incontri con paramontura, cinturino, chiusure, taglie** — `core`. Dopo T1; non tocca `pattern.rs`.
- File: `R/crates/mou-core/src/scene/{facings.rs,bands.rs,closures.rs,nest.rs}`, `R/crates/mou-pattern/src/band.rs` (`BandSpec::lap_mm`); test `R/crates/mou-core/tests/{lap_facing.rs,lap_band.rs,lap_nest.rs}`.
- Accettazione: con scollo in paramontura e bottoni c'è un solo pezzo «Paramontura davanti», coppia, e la parte D194 del davanti non si taglia; senza paramontura allo scollo resta lo sbieco, più corto di 2 × 45 mm; cinturino lungo `giro + 2e` con i segni del centro a `e` dai capi; cerniera sul centro rifiutata; annidato 38–54 verde su camicetta e chemisier.

**T5. PDF** — `sviluppatore`. Dopo T1.
- File: `R/crates/mou-io/src/pdf/lap.rs`, `R/crates/mou-io/src/pdf.rs`; test `R/crates/mou-core/tests/lap_pdf.rs`.
- Accettazione: sul pezzo linea «centro davanti», bordo, «sormonta 1,5 cm», asole e croci; in copertina «8 bottoni da 12 mm», tela adesiva, i passi (stira la tela adesiva; unisci alla paramontura dietro; cuci bordo e scollo, rifila, rivolta; in fondo cuci sulla linea dell'orlo e rivolta; asole a destra, bottoni a sinistra); per gruppi di taglie se il numero cambia; con `Laps::NONE` byte uguali; `MOU_LAP_OUT` scrive in `R/out/prove/M8/bottoni/`.

**T6. UI, esempio, golden** — `sviluppatore`. Dopo T1.
- File: `R/apps/web/src/ui/{EdgeReadout.tsx,patternLogic.ts,PatternPiece.tsx,ExtraPiece.tsx,bandLogic.ts}`, nuovi `ui/{lapLogic.ts,lap.test.ts}`, `strings.ts`, `core/{fakeClient.ts,examples.ts}`, `R/apps/web/e2e/buttons.spec.ts`, `R/crates/mou-core/examples/make_golden.rs` e `R/tests/golden/` (capi nuovi `camicetta` e `abito-chemisier`).
- Accettazione: sul centro la scelta è Piega, Cucitura, Aperto, Bottoni, con tre misure; un tocco mostra sormonta, asole e paramontura al primo aggiornamento; un Annulla toglie tutto; i due golden nuovi con cuciture sotto 1 mm alle tre taglie.

**T7. Addosso, scena e renderer** — `core`. Dopo T3.
- File: `R/crates/mou-core/src/scene/{worn_buttons.rs,drape.rs,trim.rs}`, `R/crates/mou-render/src/buttons.rs`, `R/crates/mou-core/src/app.rs`; test `R/crates/mou-core/tests/{worn_buttons.rs,buttons_pixels.rs}`.
- Accettazione: mettere o togliere i bottoni tra `open` e `buttons` non cambia la maglia; 2 capi × 9 taglie fermi con zero incroci; angolo medio attraverso il centro sotto 5°; `gpu/sim_abito_fall` entro 8 ms; i dischi stanno entro 1 mm dal telo in ogni frame di una presa.

**T8. Shader** — `geometra`. Con T7.
- File: `R/crates/mou-render/src/shaders/{buttons.wgsl,cloth.wgsl}`; test `R/crates/mou-core/tests/buttons_shape.rs`.
- Accettazione: disco di raggio giusto entro 0,5 mm a 38, 46 e 54; bordo del lato sopra a `e` ± 1 mm dal centro, su un lato solo; una timestamp query per la passata; `gpu/main` entro il budget.

## Ordine
- T1 e T2 insieme. Al commit di T1: T3, T4, T5 e T6. Dopo T3: T7 e T8.
- `pattern.rs` è solo di T3, `facings.rs` e `bands.rs` solo di T4.
- Chiusura: `check.mjs`, PDF in `R/out/prove/M8/bottoni/`, riga in «Prove in tela da fare», D197, `revisore` con due domande: verso della paramontura, e sormonte che combaciano.

## Rischi
- **Centro dritto**: il capo veste come sulla piega, non come con un centro sagomato; su un seno grande servono le pince. È la regola della sartoria, ma va detto nella guida.
- **Scollo profondo o a V**: la paramontura unita può toccarsi da sola. Allora `shape`, e resta la striscia senza fusione con un capo cucito a 45 mm dal centro.
- **Lato che sormonta**: è fisso, destro sopra sinistro. Per l'uomo basta una regola derivata, niente nel file.
- **Addosso**: senza lo strato sotto, tra un bottone e l'altro non si apre niente: il disegno è più ordinato del capo vero.

## Che cosa tagliare per primo
1. Il bordo disegnato addosso: restano i bottoni.
2. Le tre misure: resta 12 mm, ma `mm` è già nel file.
3. Il cinturino con sormonta: diventa un rifiuto con motivo.

Non si tagliano mai: sormonte speculari, centro dritto, fusione o cucitura con la paramontura dello scollo, rifiuto della versione vecchia.

## Non verificato
- Che un margine 0 su un centro aperto dia a `cut_line_wide` un bordo esattamente sulla linea del centro anche all'orlo ripiegato.
- Che `trim` possa disegnare una linea a distanza fissa da un canale su un lato solo senza un canale nuovo.
- Quale lato del corpo è quello tracciato, per «destro di chi indossa».

## Stato di T2 (`R/crates/mou-pattern/src/lap.rs`)
Fatto e verde: `lap_mm`, `lap` (striscia e linea di taglio), `front_facing` da sola e con le paramonture D194 incollate (`FacingJoin`, in alto, in basso o tutte e due), `buttons`, proptest, zero allocazioni, `pattern/lap` (1,3 µs sul davanti di `corpetto-piega` 44, budget 0,1 ms).

**Come si usa la fusione**
- La parte D194 va data nel sistema del pezzo: `FacingPiece::outline` spostato di `FacingPiece::origin`.
- `top: true` è il capo al primo punto dell'edge del centro (lo scollo, che nel contorno viene prima del centro), `false` quello all'ultimo.
- Gli edge del pezzo fuso sono 4 più uno per ogni parte incollata: bordo; capo al fondo (con il bordo cucito della parte incollata in basso); capo lontano di quella parte, se c'è; bordo interno; capo di spalla, se c'è, con i punti della parte D194 bit per bit; capo in alto, cioè scollo dalla spalla fino al bordo. Scollo e bordo sono consecutivi perché l'anello si chiude lì.
- `Shape` se la parte oltre la retta a 45 mm non è una catena sola, se il suo bordo cucito non incrocia la retta dove la incrocia il contorno (entro 1e-6 mm), o se il pezzo fuso non è semplice.

**Manca**
- La fusione è provata solo su parti fatte a mano (scollo quadro, orlo piano; 1500 casi). Serve la prova con parti vere di `facing()` su scolli tondi e a V di un golden: si può fare quando T1 dà il centro `buttons`.
- Il benchmark non misura la fusione.

**Cose trovate, diverse dal piano**
- La linea di taglio con margine 0 sul centro non finisce sulla retta del centro: il margine di scollo e orlo finisce squadrato. Se l'edge lascia il centro con più di 90° sporge oltre il centro (fino al margine intero su uno scollo a V); con meno di 90° si ferma prima. Per questo `lap` taglia prima la linea sul centro, e la formula vale per `taglio₀ ∩ {dal lato del pezzo}`. Dove si ferma prima, linea e immagine si incontrerebbero in una tacca fino alla linea di cucitura: lì la tacca è chiusa dritta (un po' di carta in più). La valle di uno scollo a V resta.
- La linea di taglio sta su una griglia di 1/131072 mm: i suoi punti sul centro distano dal centro fino a 5 milionesimi di mm. L'area torna entro 0,05 mm², non 0,01, su un centro lungo.
- `Lap::strip` ha sempre lo stesso verso di un contorno: centro (dall'ultimo punto dell'edge al primo), capo al primo punto, bordo, capo all'ultimo. È «centro, alto, bordo, basso» solo se l'edge del centro scende sul tavolo. `Lap::turns` dà gli indici.
- Bottoni con il seno: primo, seno e passo uguale sopra e sotto vincolano tutto, quindi l'ultimo non è esattamente al limite basso ma entro un passo sopra. Senza seno l'ultimo è esatto.
- Un bottone a meno di 15 mm da una cucitura che attraversa si sposta a 15 mm; se non ci sta da nessuna parte si toglie, e lì il passo può superare il massimo.
- `LapError` ha anche `Short` (meno di due bottoni).
- Non ancora guardato: un centro con il margine dell'orlo ripiegato (`free`), e una pince entro 45 mm dal centro (oggi `Shape` per la paramontura, entro `e + 10` anche per la sormonta).

## Il centro che passa sotto il cavallo (pantaloni, tuta)
- Lì i bottoni non ci sono: il centro davanti dei pantaloni è un solo edge dalla vita al punto del cavallo, e tenuto dritto per i bottoni raddrizza anche la curva del cavallo. Il pezzo si ripiega (`Flipped`, `CutCrossing`) e la stampa si blocca.
- Regola: un centro che sul corpo neutro scende a meno di 20 mm sopra il punto del cavallo (`HOOK_MM`) resta cucito e curvo, come senza bottoni, e dice perché (`LapProblem::Crotch`). Sul corpo neutro, così vale uguale in tutte le taglie. Il resto del capo si abbottona: nella tuta il corpino, fino alla vita.
- Nel file resta `buttons`; togliere i bottoni mette lì `seam`, non la piega.
- Un'apertura abbottonata sui pantaloni è una patta (tratto dritto fino a un punto, finta, curva cucita sotto): non è nel piano. Finché non c'è, si usa la cerniera.

## Stato di T1
Fatto: dato, comando, appiattimento, tipi vuoti di T3 e T5. Differenze dal piano:
- Nel file la voce è `{piece, curve, kind:"buttons", mm:12}`; nei comandi `CentreKind` è `{"buttons":{"mm":12}}`, le altre tre restano stringhe.
- `Command::SetButtons` è già scritto (`engine/buttons.rs`): T3 non deve farlo. `mm: null` toglie solo i bottoni e lascia un centro cucito o aperto com'è.
- Un pezzo con una piega e un centro abbottonato tiene dritta la piega; il centro abbottonato può quindi dare `bent`.
- `Centre::buttons` e `ShownCentre::buttons` in `pattern.rs` danno a T3 il diametro per ogni edge. `PatternScene::laps()`, `SizePrint::laps`, `PrintMeta::laps` e `NestedSizes::laps` ci sono e sono vuoti.
- Lo schema per l'AI (`sketch.schema.json`) non nomina i bottoni.

## Stato di T4
Fatto: `FacingSet::joins` e `merge`, cinturino con sormonta ai due capi, rifiuto di cerniera e spacco, annidato, sbieco. Differenze dal piano:
- `merge` non distrugge: le parti incollate restano da parte e tornano con un'altra lista. `FacingSet::glued` dice quali sono.
- Il cinturino ha `BandPiece::lap_mm` accanto a `overlap_mm`, che con i bottoni vale `2e`. Le tacche ai due capi sono il centro (`BandMark::Opening` nel core, «centro davanti» nel PDF). Un cinturino che comincia a un'altra apertura più lunga non sporge al centro abbottonato: resta cucito sopra, come le altre aperture.
- Una linea di centro con anche un solo pezzo abbottonato rifiuta la cerniera e lo spacco per intero, pure dove il resto è cucito.
- Annidato: sormonte su altri edge, di altra larghezza o rifiutate in una taglia sola danno `structure` con il pezzo.
- Annidato: un pezzo abbottonato si allinea sulla retta del suo centro, come uno sulla piega, e il seme conta solo in altezza. Non rifiuta mai la stampa.
- Agli angoli del bordo la paramontura ha la linea di taglio del capo (`match_corners`), senza lo smusso degli angoli acuti; all'orlo, dove i margini sono diversi, resta la sua.
- **Una sola apertura** (`engine/buttons.rs`, dal collaudo). Quando un centro prende i bottoni la prima volta, appena il tavolo è calcolato il core guarda se bastano: fila tenuta da bordo a bordo, non presa in una cucitura, e «ci si entra?» che dice di sì da lì. Se bastano, nello stesso passo di Annulla: cuce l'altro centro se era aperto (non lo chiudeva niente, serviva solo a infilarlo); toglie la cerniera che il cinturino, ora aperto ai bottoni, tiene chiusa in cima, e quel tratto si cuce. `interaction.buttons` dice che cosa ha chiuso, finché quello è l'ultimo passo.
- **Il confine**: una cerniera che si apre ancora non si tocca mai, si dice solo che non serve (`PatternView::spare_openings`). Il file non dice se l'ha messa il programma o la persona, e aggiungerlo sarebbe un cambio di formato; una cerniera chiusa sotto il cinturino invece non funziona chiunque l'abbia scelta, quindi si toglie comunque. L'apertura che il programma trova da solo (D116) non è nel file e sparisce già con un centro aperto. Cambiare diametro non richiude ciò che si è riaperto a mano.
- Se i bottoni non bastano (la tuta, dove si fermano in vita) non si chiude niente, e di un centro rimasto aperto si dice che lì serve una cerniera. Con due centri aperti «Si apre tutto…» nomina quello con i bottoni.
- **Tela**: un pezzo sulla piega cominciava sempre una fila sua, e un dietro appena più alto del davanti ne prendeva un'altra: il corpetto diceva 1 m e ne bastano 0,6. `fabric_need` prova anche con i pezzi sulla piega per primi e gli altri accanto, e tiene la più corta.
- Lo sbieco si ferma alla paramontura del davanti (`Lap::facing_in_mm`, di norma 45 mm) da ogni lato di un centro abbottonato, a taglia singola e annidato.
- `camicetta` e `abito-chemisier` arrivano con T6: qui l'annidato 38-54 è provato su `corpetto-piega`.
- `GarmentLap::caught` e `LapNote::caught` (capo in alto, capo in basso) dicono in quale cucitura si prende un capo della fila. Il passo `Lap` viene prima di quella cucitura; nel PDF il testo e l'ordine sono di mou-io.
- **Oltre la cucitura il centro è aperto** (bottoni sul corpetto e «Aperto» sulla gonna, o il contrario, o bottoni di un'altra misura): niente sormonta, `LapProblem::Beyond`, con la frase che dice di mettere gli stessi bottoni anche lì, cucire o mettere sulla piega. Un capo aperto dallo scollo all'orlo non può avere i due davanti cuciti in vita come un pezzo solo, e finire a mano il fondo della sormonta sopra una cucitura che gira è troppo per chi comincia. `caught` c'è solo se oltre la cucitura il centro è cucito o sulla piega (`tests/laps.rs`, tutte le combinazioni contro «Ci si entra?»).
- Le tacche delle pinces del bordo sono in `LapFacingCut::marks`. In una fila su due pezzi la paramontura ha una sola larghezza, la più stretta: se una pince stringe solo il corpetto, si stringe anche la gonna e alla vita i due bordi interni combaciano.

## Stato di T7 e T8
Fatto: `scene/worn_buttons.rs`, `mou-render/src/buttons.rs`, `buttons.wgsl`, cinturino addosso da `e` prima del centro. Differenze dal piano:
- Al posto di `ButtonAnchor` ci sono `WornButton` (quattro vertici del centro, due per metà) e `RibbonVertex` (un punto su un triangolo del telo): asole e bordo della sormonta sono strisce di stoffa appoggiate al telo. Posizioni, normali e cuciture che la striscia attraversa si leggono sulla GPU (il buffer del trim è anche `STORAGE`).
- Passare da `open` a `buttons` cambia la maglia, perché il centro abbottonato è appiattito dritto e quello aperto no (T1). Resta ferma cambiando la misura dei bottoni: cambiano solo i pesi dei cardini.
- Rigidezza ×4 entro `e` dal centro (`LAP_TIMES`), sulle due metà.
- Il capo sopra del cinturino è quello cucito alla metà destra di chi indossa, come la sormonta del capo: davanti è il capo destro del cinturino, dietro il sinistro. Il bottone è a 20 mm da quel capo, quindi a `e − 20` dal centro. Il cinturino senza bottoni sul centro non cambia.
- Angolo attraverso il centro: il test lo confronta con lo stesso capo sulla piega, non con 5°. Abito 38: 5,2° (12,9° sulla piega); abito 46: 3,4°; gonna guidata 0,9° e 2,3°.
- Nessuna passata nuova: si disegna dentro `main`, che ha già la sua timestamp query.
- `buttons_shape.rs` misura sull'immagine, a 38, 46 e 54: raggio entro 0,15 mm, bordo della sormonta entro 0,5 mm di stoffa. Su una gonna stretta il telo si tende e in aria `e` è fino al 5% più largo.
- `buttons_golden.rs`: `camicetta` e `abito-chemisier` a 38, 44 e 54, zero incroci a capo fermo e dopo una presa. Il centro dei dischi non si stacca dal telo; il bordo sta entro 0,6 mm a capo fermo, ma su una piega tirata a mano arriva a 4,5 mm, perché il disco è rigido.
- Una fila rifiutata lascia il cinturino di un centro aperto: 30 mm da una parte, con bottone e asola suoi (`lap_refused.rs`). I cinturini leggono le sormonte che reggono; se cambiano dopo il taglio, si rifanno nello stesso passaggio.
- Non fatte: le misure di `gpu/main` e `gpu/sim_abito_fall`.
- `lap_bytes.rs` prova che senza bottoni non cambia niente; con `MOU_BYTES_OUT` scrive le impronte da confrontare con un'altra versione.
