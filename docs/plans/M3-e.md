# M3 — Tappa E: pince proposte, abito, chiusura della milestone (piano aggiornato dopo la tappa D, 2026-11-22)

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Sostituisce T37–T42 e le righe E1–E3 di `docs/plans/M3.md` (sezioni 7 e 9, e i punti di 2.7 e 4 indicati sotto). Il resto di quel piano vale.

Note dell'architetto alla consegna. Niente è stato eseguito. `mou-pattern/src/darts.rs` è solo un'intestazione e `FlatPiece.darts` non esiste: T37 e T38 partono da zero. Che `spread` accetti un orlo a ventaglio quando la vita di fronte è divisa dalla bocca di una pince del corpetto **non è verificato**: T41 parte da una sonda. I tempi della proposta sono una stima (`flatten_bodice_front` 5,1 ms per candidato). Precondizione: M1 e m1 della revisione D su `main` (oggi `hem.rs` è modificato e non committato) e T36 chiuso.

## 1. Obiettivo e criterio
Chiudere la M3. Servono: `abito` come settimo capo golden, dal corpo al PDF alle tre taglie, con la cucitura in vita uguale sui due lati entro 1 mm; "Proponi una pince" accesa, oppure spenta e dichiarata se non passa la controprova; i sette criteri operativi di `M3.md` sezione 1 verdi; la revisione di milestone senza gravi.

## 2. Cosa cambia rispetto a `M3.md` (decisioni dell'architetto, reversibili, da copiare in `DECISIONS.md`)
- **L'abito nasce senza aperture sui corpetti con pince.** Il giudizio "serve prima dell'abito" di `M3-c-1.md` (a) valeva per una baschina o un corpetto arricciato. Un abito cucito in vita non apre il corpetto. Dopo T30e gli orli dei corpetti si aprono (356 aperture riuscite contro 255); il resto resta rifiutato `Hinge` per struttura. Rifare la regola delle cerniere attorno alle pince è lavoro `high` su `spread.rs`, appena stabilizzato (2.145 aperture, 0 difetti): fuori dalla M3, dichiarato.
- **Abito versione M3.** Corpetto a specchio con le sue quattro pince (ricetta di `corpetto-piega`), senza maniche. Gonna a mezza ruota (ricetta di `gonna-ruota`: linea a 40 mm sotto la vita, orlo +500, `SetHemFan 45`). I due condividono la linea di vita. Davanti sulla piega, centro dietro `Cucitura` su corpetto e gonna (lampo: la guida dice fin dove chiudere). Agio 5 mm (`folded_mm2` = 0 alle nove taglie).
- **Perché questa via.**
  - Le pince dei golden sono tagli tesi con un solo nodo sul bordo. La vita resta una linea sola del corpo, divisa nello stesso punto per i due pezzi (`seams.rs`, "What is a seam"): i due lati sono uguali per costruzione.
  - La gonna a ruota non ha pince proprie e sta lontana dal cavallo.
  - Tutto il resto è già golden.
- **Tolti dalla versione di `M3.md` sezione 4:** centro davanti `Open` allacciato (con la vita a misura il capo non si infila senza la lampo dietro), fasce all'americana (scollo nuovo vicino al collo non vestibile), tubino (i fianchi non convergono). Vanno nei rimandi.
- **Pince proposte: il disegno di 2.7 regge**, con cinque correzioni (sezione 3).
- **Guida.** Una sezione "M3" in `docs/prova-tela.md` (già usata per B, C, D), non un file `prova-tela-M3.md`. Il criterio 6 si legge così.

## 3. Pince proposte: cosa resta e cosa cambia
Restano: stato derivato mai salvato; apice a 15 mm dal centro dei 25 cm² più tirati (`tight_face`); candidati provati davvero; soglia "almeno un quarto in meno e bocca ≥ 4 mm"; controprova a 38/44/54 entro 1,5 punti dalle pince a mano; accettata = 2 nodi + 1 linea tesa con la bocca agganciata, un solo Annulla; budget 150 ms in tutto e 8 ms per fetta. Cambiano:
1. **Misura.** Si propone solo dal "tira" (tessuto più corto del corpo), mai dall'"avanza". Su una nota di solo tessuto in più il pulsante non c'è.
2. **Testo del rifiuto** senza agio (T28): "qui una pince non basta: serve una linea di taglio".
3. **Due passate.** Tutti i candidati con l'appiattimento d'anteprima; i due migliori confermati con quello assestato. Motivo: T13b ha mostrato bocche da 24,0 a 17,2 mm tra anteprima e forma assestata. Il lavoro a fette usa i passi di `FlattenJob`.
4. **Candidati esclusi.** Archi su un centro (piega, cucitura o aperto: `bent`); labbri e gambe di pince; bocca a meno di 30 mm da un'altra bocca o da un angolo del pezzo (`outline.rs` salda a coppie); apice a meno di 40 mm da un altro apice; candidato che dà `Overlap`, `Flipped` o contorno che incrocia.
5. **Pezzi con un'apertura o un ventaglio: nessuna proposta.** Una pince sbarra le fenditure e farebbe rifiutare l'apertura esistente. La frase dice di richiudere prima il bordo. Dichiarato.

La proposta lavora sulla superficie con agio; i nodi sono punti del corpo e seguono le taglie come le pince a mano. Con lo Specchio la linea accettata è riflessa come ogni linea. La proposta cade se cambiano corpo, agio, linee, pezzo o apertura.

## 4. Task
| Task | Cosa fa | File | Dip. | Si chiude quando |
| --- | --- | --- | --- | --- |
| **T37** Larghezza delle pince e fenditura di prova | `FlatPiece.darts` (arco, bocca e massimo in mm); `darts::slit` lungo spigoli dal bordo a un vertice, su buffer riusati | `mou-pattern/src/{darts.rs,flatten/checks.rs,piece.rs}`, `flatten_golden.rs` | T36 | Bocche dei golden entro 0,05 mm da quelle fissate in `flatten_golden.rs`; fenditura = taglio vero per una pince lungo spigoli; proptest half-edge sulla mesh fenduta |
| **T38** Proposta di pince | `DartProposer::{new, start, advance(max_steps), best, candidates}`, due passate, esclusioni della sezione 3, span `propose` | `mou-pattern/src/darts.rs`, `mou-core/tests/darts_golden.rs`, bench | T37 | Controprova: corpetto senza pince a 38/44/54, due proposte accettate entro 1,5 punti dalle pince a mano; nessuna proposta sotto il 4%, su centri, labbri, pezzi aperti; `pattern/dart_proposal` ≤ 150 ms, fetta ≤ 8 ms; zero allocazioni dopo `new` |
| **T39** Strumento e protocollo | `proposeDart { piece }`, `acceptDart`, `dismissDart`; `PatternView.proposal`; `PatternEdgeView.dartMm`; accetta = `AddNode` ×2, aggancio, `AddCurve` in un passo, annullato in blocco se rifiutato. Primo commit: solo tipi e client finto | `mou-core/src/{tool/propose.rs,command.rs,update.rs}`; `scene/pattern.rs` solo per `dartMm` (nessun nodo nuovo: legge `mesh()` e `flat()`); `tool_edit.rs`, bindings | T38 | Accetta + Annulla = documento di prima al byte; proposta mai nel file né nel PDF (test); incrementale = motore nuovo con "accetta" nelle sequenze; `scene/pattern_update` ≤ 16 ms mentre la proposta lavora |
| **T40** Web: "Proponi una pince" | Pulsante nella nota "tira", attesa visibile, tratteggio su corpo e tavolo con "toglie circa il 5%", tocco per accettare, tocco fuori per scartare, frasi dei rifiuti, bocca in mm sul bordo | `apps/web/src/ui/{PatternTable.tsx,PatternPiece.tsx,strings.ts}`, e2e | T39 (client finto dal primo commit) | e2e: corpetto senza pince → proposta → accetta → Annulla; nessuna logica geometrica nella UI |
| **T41** Abito di riferimento | Prima una sonda: corpetto + mezza ruota sulla stessa vita, nove taglie. Poi ricetta `build_dress`, `tests/golden/abito/`, voce "Abito" in Esempi, un caso nelle sequenze incrementali | `mou-core/examples/make_golden.rs`, `tests/golden/abito/`, `golden_recipes.rs`, `mou-core/tests/dress_golden.rs` (nuovo) | T36 | 38/44/54 fino al PDF: i quattro tratti di vita come cuciti entro 1 mm (attesi sotto 0,01); fianchi di corpetto e gonna sullo stesso nodo di vita; ventaglio entro 0,1°; nessun `Flipped` né rifiuto; `golden` 7 capi × 3 taglie; `wasm-parity` entro 10⁻⁴ mm |
| **T41b** Solo se la sonda è rossa | Il ventaglio dell'orlo con il tratto di fronte fatto di due bordi | `mou-pattern/src/spread.rs`, `spread_golden.rs` | T41 | Sonda verde; gli altri sei golden identici al byte; `pattern/spread` ≤ 0,5 ms |
| **T41c** Forma all'ascella, spalle strette | Spostamento verso il braccio limitato alla distanza dalla parete opposta della piega. Un solo tentativo | `mou-mesh/src/body/form.rs`, `tests/body_form.rs` | — | Nove taglie identiche al bit (nessun golden si muove); `NARROW_SHOULDERS` da 8 a 2 mm su 40.000 casi; `body/form` nel budget. Se le taglie si muovono: annullato e dichiarato |
| **T42** Chiusura | Controllo completo, baseline unica ad albero fermo e a corrente, PDF, guida, `PROGRESS.md`, budget dell'agio e della proposta in `docs/PLAN.md` | script, `benches/baselines/`, `out/prove/M3/`, `docs/` | T40, T41 | `MOU_E2E_PORT=4174 node scripts/check.mjs --strict` esce con 0; `app_no_alloc` verde a macchina scarica |

## 5. Ondate (due autori mai sullo stesso file)
| Ondata | In parallelo | Note |
| --- | --- | --- |
| E1 | T37 → T38 (geometra, `darts.rs`) · T41 (core, ricette e golden) · T41c (secondo geometra, `mou-mesh`) | T41b, se serve, va al secondo geometra dopo T41c |
| E2 | T39 (core) → T40 (sviluppatore, sul client finto dal primo commit di T39) | `scene/pattern.rs` lo tocca solo T39 |
| E3 | T42 → revisione di milestone → correzioni → nuova revisione finché restano gravi | **Stop: prova in tela e smoke desktop a schermo sbloccato** |

## 6. Chiusura della milestone M3
- **Golden finali:** `gonna`, `corpetto`, `gonna-piega`, `corpetto-piega`, `gonna-ruota`, `corpetto-manica`, `abito`. Sette capi × tre taglie fino al PDF; peggiore cucitura come cucita sotto 1 mm (oggi 0,08).
- **PDF** in `out/prove/M3/`, taglia 44, A4 e A0: `gonna-ruota`, `corpetto-manica`, `abito`. Build app e web nella stessa cartella. Riga in "Prove in tela da fare".
- **La guida chiede:** quadrato di prova; i quattro tratti di vita dell'abito e le tacche; se pince del corpetto e fianchi cadono dove dice la carta; lampo dietro; orlo pareggiato dopo un giorno appeso (m5); arricciatura del colmo tra ogni coppia di tacche (m9); dove tira (conferma delle soglie 4% e 12%); foto.
- **Revisione di milestone** (`revisore`, esito in `docs/reviews/M3-1.md`). File: `darts.rs`, `tool/propose.rs`, `scene/pattern.rs`, `spread.rs`, `hem.rs`, `seams.rs`, `body/{ease.rs,form.rs}`, ricette, guida. Domande:
  1. L'abito si cuce in vita?
  2. La proposta accettata dà lo stesso stato di un motore nuovo, in ogni ordine con orlo, apertura e agio?
  3. Può una proposta accettata bloccare la stampa (`Overlap`)?
  4. Il file contiene solo sorgenti?
  5. Quali test allentati coprono un difetto?
  6. I sette criteri di `M3.md` sono tutti veri?
- **Da chiudere prima della M4:**
  - M1 e m1 della revisione D;
  - baseline registrata (mancano gli id di apertura, agio, proposta; `pattern/hem` è a 14,2 µs contro 93);
  - smoke desktop a schermo sbloccato;
  - T41c, oppure il suo esito dichiarato;
  - `OPEN_TOL_MM` fissa in `centre_golden.rs:66` (stessa causa già corretta altrove; con T42).
- **Passano dichiarati:**
  - **Angolo bordo–piega ±2°.** Il revisore C ha detto di lasciare cadere ±1°; `on_the_table_too` resta `#[ignore]` con la nota.
  - **Forma all'ascella con spalle strette**, se T41c è annullato. Alle nove taglie non succede. La M4 deve far collidere il tessuto con la pelle, non con la forma.
  - **CI su Linux e Windows mai girata**. Con la M4 pesa di più: gli shader di calcolo girano solo su Metal finché non parte.
  - Aperture dei corpetti con pince; pince su pezzi aperti.
  - Campo dell'agio fermo durante un gesto.
  - Spigoli fino a 4,2° sugli spigoli corti del bordo.
  - Proptest `curve_props` a 3.000 casi.
  - Estremi dei cursori della forma.
  - Salva, Apri e PDF dentro l'app desktop mai provati da un test.
  - Minori di UI su telefono.
  - Nessun push fatto e cartelle di build da cancellare (decide l'utente).

## 7. Rischi e ripieghi
| Rischio | Ripiego |
| --- | --- |
| R1 La proposta non passa la controprova | Funzione spenta dietro un flag, dichiarata; T39 e T40 non partono; il criterio 5 perde la voce "proposta" con una riga in `PROGRESS.md` |
| R2 Il ventaglio rifiuta la gonna con la vita divisa dalle pince del corpetto | T41b; se non regge in tre tentativi: gonna dell'abito svasata con il solo orlo allungato, senza ventaglio |
| R3 La proposta sfora 150 ms con la conferma assestata | Conferma di un solo candidato; poi solo anteprima, con "circa" nel testo e il numero vero dopo l'accettazione |
| R4 Una pince accettata dà `Overlap` a un'altra taglia (legame della bocca fragile, noto dalla M2) | Il rifiuto di stampa esistente lo dice; la controprova gira alle nove taglie e lo conta; dichiarato se sopra zero |
| R5 T41c muove le taglie | Annullato, dichiarato; nessuna rigenerazione dei golden in questa tappa |
| R6 La prova in tela sposta le soglie 4% e 12% | Le soglie sono costanti lette dalla proposta: cambia il numero, non il codice |

## 8. Cosa tagliare, in ordine, se la tappa si allunga
1. Trascinare la bocca tra i candidati prima di accettare (dopo, la linea si sposta come ogni linea).
2. `dartMm` sul tavolo (resta in guida).
3. T41c dichiarato.
4. Le pince proposte intere (T38–T40), dietro il flag.

**Non si tagliano:** T41 con il criterio della vita, i PDF, la baseline, la revisione di milestone.

**Rimandi dichiarati oltre a quelli di `M3.md` sezione 4:** abito allacciato davanti, fasce all'americana, tubino, baschina e ogni apertura su un pezzo con pince.

## 9. Decisioni dell'utente
Nessuna blocca: la forma dell'abito è una ricetta, il formato del file non cambia. Da riferirgli senza fermarsi:
- l'abito della M3 non è quello di `docs/PLAN.md` (né volant, né fasce, né tubino);
- la CI su Linux e Windows non è ancora partita;
- lo smoke desktop chiede lo schermo sbloccato;
- le tre prove in tela (B, C, M3) sono in attesa.

## 10. Cosa si aspetta la M4
**Pronto:** contorni finali dei pezzi in f64; tabella delle cuciture con verso, tacche e rapporto (lunghezza come cucita); labbri delle pince come cuciture; agio; BVH della pelle; corrispondenza tra il piano e il corpo per i pezzi tracciati.
**Manca, e va nel piano della M4:**
1. Pezzi interi e copie in specchio come dato derivato ("rendi vera la metà riflessa" è stato rimandato).
2. Posizione iniziale in 3D della carta aggiunta da orlo allungato e apertura, che non ha un punto sul corpo.
3. Bordi liberi arricciati senza un pezzo a cui cucirsi (fondo della manica, vita senza cinturino): aspettano i pezzi liberi.
