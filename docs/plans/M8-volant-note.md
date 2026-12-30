# M8 — Volant a cascata: note

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

## Da T2 — la sonda (2026-12-28)

File: `crates/mou-core/tests/flounce_probe.rs`. Nessun file di `src/`, nessuno shader e nessuna costante del prodotto è stato toccato. Soglie P1–P6 e regola d'arresto applicate come sono scritte nel piano (§8).

**In breve.** Il volant fatto a mano entra nel solutore senza toccare `src/`, non incrocia, si ferma e sta attaccato, sull'orlo e nella cucitura a tre strati. A occhio è un volant che cade a onde in tutti e due i casi. **Nessun caso però passa tutte e sei le soglie come sono scritte:** P5 fallisce ovunque (di poco sulla lunghezza, e per come sono fatti gli anelli sul numero di creste), e sull'orlo della gonna a ruota fallisce il costo (P6: +40% di vertici). La cucitura a tre strati va meglio dell'orlo, al contrario di quanto il piano temeva.

### L'attrezzo accetta un pezzo in più

Sì, verificato nei primi 15 minuti. Le porte pubbliche bastano:

- `mesh_piece` con un `PatternPiece` scritto a mano (il settore: 4 tratti);
- `pack_taped` e `pack_touch`: prendono una lista qualsiasi di pezzi e di `Link`; il volant è un pezzo in più in coda, con i suoi `Link` (`rest1 = 0`) aggiunti a quelli di `sew`;
- `weld_classes` legge i `Link`, quindi il contatto esclude l'attacco da solo, come dice il piano;
- `sew::loops` gira sul capo senza volant: i vertici del volant vengono dopo, gli indici restano buoni.

`Worn::of` di `sim_probe` non espone mesh, posa e cucitura, quindi la sonda rifà quei passi da sé con `sim_garment` (`Pieces`, `OnBody`, `place_piece_on`, `sew`, `loops`).

### Che cosa gira

- Solutore di riferimento su CPU con il contatto del prodotto: `touch::step`, `TouchTuning::GPU` (V3), liste rifatte ogni `TOUCH_REFRESH_GPU` = 10 sottopassi, 16 posti, 30 sottopassi, Tela, compressione morbida, crescita e rampa in 1,5 s, campo della pelle del prodotto (`skin_field`).
- Volant: 80 mm, ×2, quindi `r` = 80 mm. Anelli da `n = ceil(θ / θmax)`, ognuno meshato da `mesh_piece` a 15 mm, bordo interno con i segmenti del bordo del capo, drittofilo lungo il raggio a metà settore. Gli anelli sono cuciti tra loro lungo i tagli.
- `gonna-ruota`: volant su tutto l'orlo (2415 mm alla 44: 6 anelli da circa 5 rad; 5 alla 38, 6 alla 54).
- `abito`: volant sugli ultimi 509 mm della cucitura del fianco della gonna, fino all'orlo (2 anelli da 3,18 rad: `θ` = 6,36 supera `θmax` = 5,98 di poco, quindi due mezzi anelli).
- Ogni caso gira due volte insieme, con e senza volant, per i confronti di P3, P4 e P6.

**Come ho letto le soglie dove il piano non dice come misurare** (deciso prima di vedere i numeri):

- P4: differenza dell'altezza media dell'orlo e della vita, con e senza volant. Lo spostamento vertice per vertice è stampato accanto ma non giudicato: le pieghe di una gonna cadono altrove e si spostano di centimetri. Vita della gonna = l'anello alto del bordo; vita dell'abito = i vertici del capo all'altezza dove comincia il volant (±10 mm).
- P3 "non peggiori di 0,2 mm": la coppia più aperta del capo, con contro senza.
- P5 creste: lo scarto del bordo esterno di lato rispetto a come pende; una cresta sale e scende di almeno 5 mm (`CREST_MM`). Lunghezza: bordo esterno in 3D contro la carta.

### Tabella (posa che cresce, legatura a catena)

| Caso | Vertici in più | P1 incroci in posa | P2 fermo | P3 attacco / cuciture | P4 orlo / vita | P5 creste per anello / bordo esterno | P6 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| gonna 38 | +1478 (+40%) | 0 ok | 6,37 s, 0 incroci ok | 0,03 / 0,30 contro 0,11 ok (+0,19) | −2,4 / 0,0 ok | 4 5 5 4 3 / 97,0–97,8% **no** | +76% tempo **no** |
| gonna 44 | +1560 (+40%) | 0 ok | 6,55 s, 0 ok | 0,08 / 0,26 contro 0,07 ok (+0,19) | −3,03 / 0,0 **no** | 2 5 4 3 2 3 / 96,7–98,1% **no** | +64–80% **no** |
| gonna 54 | +1692 (+38%) | 0 ok | 7,03 s, 0 ok | 0,05 / 0,37 contro 0,08 **no** (+0,29) | −4,3 / 0,0 **no** | 3 4 3 2 5 3 / 97,4–98,2% **no** | +88% **no** |
| abito 38 | +334 (+7%) | 0 ok | 6,93 s, 0 ok | 0,06 / 0,71 contro 0,55 ok | −1,6 / −0,8 ok | 1 1 / 97,5–97,9% **no** | +5% ok |
| abito 44 | +322 (+6%) | 0 ok | 5,95 s, 0 ok | 0,08 / 0,35 contro 0,24 ok | −0,5 / −0,7 ok | 1 2 / 97,4–97,6% **no** | +10% ok |
| abito 54 | +334 (+5%) | 0 ok | 6,63 s, 0 ok | 0,11 / 0,28 contro 0,20 ok | −0,4 / −0,5 ok | 1 1 / 96,9–97,6% **no** | +8% ok |

Misure in mm. Incroci contati con `cross::crossings` (esatto) in posa, ogni 0,25 s e alla fine: zero sempre, in tutte le righe. Nessun NaN; velocità massima dopo la crescita 320–530 mm/s (la soglia di esplosione è 5000). La gonna 44 rifatta una seconda volta dà gli stessi numeri.

### Varianti

| Variante | Esito |
| --- | --- |
| abito 44, legatura a tre coppie | P1–P4 e P6 ok come la catena. Attacco 0,17 (catena 0,08), cuciture del capo 0,25 (catena 0,35). P5 uguale. |
| abito 44, posa a forma vera | **Perde.** Parte pulita (0 incroci) ma non si ferma: 987 mm/s fissi a 10 s, attacco aperto 2,8 mm, fino a 4 coppie incrociate durante la caduta. Un anello resta dalla parte sbagliata di uno strato e la cucitura tira contro il contatto. |
| gonna 44, posa a forma vera | **Perde.** La mia posa a mano parte già con 325 coppie incrociate e non si ferma (753 mm/s). Qui il difetto è della posa fatta a mano, non dice altro. |
| abito 38, tre coppie | P1–P4 e P6 ok. Fermo a 7,02 s. Attacco 0,19, cuciture 0,69 contro 0,55 (catena 0,71). P5 uguale (1 1). |
| abito 54, tre coppie | P1–P4 e P6 ok. Fermo a 6,53 s. Attacco 0,12, cuciture 0,20 contro 0,20 (catena 0,28). P5 uguale (1 1). |
| gonna 44, volant a passo 18 mm (fuori dalle varianti di T2: è il punto 3 del §6) | **Resta fermo**: 6,53 s, zero incroci in posa e a riposo. +1138 vertici (+29% invece di +40%), tempo su CPU +26%. Orlo −2,9 mm (P4 ok). Cuciture 0,29 contro 0,07 (+0,22: P3 **no** per 0,02). Creste 2 5 3 3 3 2, bordo 97,4–98,2% (P5 **no**). P6 resta **no**. A occhio è ancora un volant, con pieghe un po' più spigolose. |

**Vince: posa compressa che cresce + legatura a catena.** Le tre coppie sono una alternativa valida alle tre taglie (tengono meglio le cuciture del capo, un po' peggio l'attacco); la catena è più semplice e basta.

### Le immagini, guardate

Cartella `out/prove/M8-volant/sonda/` (non è in git: `out/` è ignorata). Per ogni corsa cinque viste (`front`, `side`, `quarter`, `under`, `near`), `.bmp` e `.png`. Volant arancione, capo azzurro.

- **Orlo della gonna**: sì, è un volant. Il bordo si apre a campana e fa coni larghi e regolari, 4–5 per giro di anello; da sotto (`gonna-ruota-54-grow-chain-under.png`) si vedono bene. Non è stropicciato e non ci sono grinze piccole. Le onde sono larghe, da balza ×2, non fitte.
- **Fianco dell'abito**: sì, è una cascata, ma solo nella parte bassa. Il volant scende a zig-zag lungo la cucitura, 3–4 falde, e finisce in punta sotto l'orlo (`abito-44-grow-chain-quarter.png`, `abito-38-grow-chain-side.png`). In alto, dove il fianco lo regge, resta una fascia piatta e dritta: pochi centimetri alla 38, circa un terzo della lunghezza alla 54 (`abito-54-grow-three-quarter.png`). Una sarta lo vedrebbe come un volant che "si apre tardi".
- Nell'abito 54 si vede un puntino color pelle alla vita, sopra l'inizio del volant, e uno al giromanica. Non ho controllato se ci sono anche senza volant.
- Quello che non si vede bene: le immagini sono a facce piatte, senza ombre; i triangoli da 15 mm si vedono nelle pieghe più strette.

### Perché P5 fallisce, senza spostare la soglia

- **Lunghezza (98%)**: il bordo esterno a riposo è lungo il 96,7–98,2% della carta in tutti i casi, anelli e taglie. Mancano 0,2–1,3 punti. È uguale ovunque, quindi non è la crescita rimasta a metà: è la tela che si lascia accorciare un poco dentro le onde (compressione morbida). Non l'ho dimostrato.
- **Creste per anello (3)**: sull'abito i due anelli sono mezzi giri, e un mezzo giro fa 1–2 onde. Sulla gonna gli anelli da 5 rad ne fanno da 2 a 5; due creste stanno a cavallo di un taglio e non contano in nessuno dei due anelli. Contate sul bordo intero: gonna 44 **21 creste su 4,8 giri (4,4 a giro)**, abito **3 creste su 1,0 giri (3,0 a giro)**. Se la soglia voleva dire "3 per giro" passerebbe; scritta "per anello" non passa. Decide chi ha scritto il piano.

### Perché l'orlo fallisce P3, P4 e P6

- **P6**: un volant 80 mm ×2 su 2,4 m di orlo sono 1500–1700 vertici, non i "circa 600" della scelta 6. I vertici valgono circa `L × w × (1 + f) / 2 / 225`: 600 vertici sono 1,1 m di linea a 80 mm ×2. Il tempo su CPU sale più dei vertici (+64–88% per +40%); è indicativo, la macchina era carica (carico 45–54). Colori dei link 1 → 3 sulla gonna (2 dispatch in più a sottopasso); sull'abito restano 3. Colori dei triangoli invariati.
- **P4**: l'orlo scende di 2,4 / 3,0 / 4,3 mm (38 / 44 / 54) sotto il peso del volant. La vita non si muove (0,04 mm). Alla 44 manca la soglia di 0,03 mm.
- **P3 alla 54**: la coppia più aperta del capo passa da 0,08 a 0,37 mm (+0,29, soglia +0,2). Resta sotto 1 mm del criterio dei golden.
- **I 16 posti**: righe piene ci sono già senza volant (gonna 44: 166 insieme). Con il volant: 173 alla 44, 277 alla 38 (senza: 4), 39 alla 54 (senza: 1). A ×2 quindi i 16 posti si riempiono, ma nessun incrocio ne è uscito.

### Che cosa serve a T6

1. **Posa `Beyond` (bordo)**: il vertice a distanza `d` dal bordo interno e alla frazione `f` dell'anello sta a `d` oltre il punto del bordo alla stessa frazione, lungo la direzione che esce dalla tela (nel piano del triangolo di bordo, perpendicolare al lato). La direzione va lisciata (qui media su 5 punti) o le righe si aprono a ventaglio dove una cucitura gira il bordo. Poi fuori dalla pelle con il campo.
2. **Posa `Fin` (cucitura)**: stessa cosa, direzione = normale del campo della pelle resa perpendicolare alla cucitura, inclinata di 30° verso dietro.
3. **Metrica di partenza** = `JᵀJ` della posa, triangolo per triangolo, come fa `place.rs`. Compressa fino a 0,25 sul bordo esterno: cresce senza incroci.
4. **Attacco**: `Link` vertice `k` del bordo interno ↔ vertice `k` di **un solo lato** (catena). Il bordo interno deve avere i conteggi del bordo del capo.
5. **Anelli cuciti tra loro** lungo i tagli, coppia per coppia; l'estremo interno di due anelli vicini e il vertice del capo sono tre vertici legati a due a due.
6. **Nessun cardine attraverso l'attacco.** La sonda usa `pack_taped`, che non ne mette. Il prodotto usa `pack_stiffened`, che mette un cardine dove due lati di bordo sono cuciti e partono entro 3 mm: con questa posa l'attacco parte a zero, quindi **lo metterebbe**. T6 deve escluderlo.
7. `Loops`: la sonda aggiunge l'attacco dopo `sew`, quindi **non dice** che cosa fa `Loops` quando un orlo diventa cucitura. Dice solo questo: l'orlo della gonna a ruota è già un anello `Bare`, senza nastro, quindi lì non c'è un nastro da perdere; e il bordo esterno del volant senza nastro si ferma. Un bordo `High` con il nastro (scollo, vita) non è provato.
8. Per il costo sull'orlo (P6) serve una decisione prima di T6: un limite sulla lunghezza della linea (600 vertici = 1,1 m a 80 mm ×2), oppure un budget più largo. Il passo di 18 mm da solo non basta: porta +40% a +29%.

### Non verificato

- Il solutore su GPU e gli shader: solo l'oracolo su CPU con `TouchTuning::GPU`. Il tempo vero a passo su GPU non c'è.
- `pack_stiffened` (orli e margini più rigidi, cardini sulle cuciture): la sonda impacchetta con `pack_taped`.
- Ricchezza ×3 e altezza 150; altri tessuti; taglie diverse da 38, 44, 54.
- L'orlino arrotolato sul bordo esterno (più rigido e più pesante) non è modellato.
- Scollo e fondo manica; volant che non arriva all'orlo; cucitura sul lato x < 0.
- `Loops` e nastri quando il bordo del volant passa da `sew` (punto 7 qui sopra).
- La causa del 2–3% che manca al bordo esterno.
- `cargo test --workspace` non è arrivato in fondo: tagliato dopo 9 minuti a macchina carica, 7 binari verdi e nessun fallimento fin lì. C'è solo un file di test nuovo, `#[ignore]` ed escluso da wasm. Fatti e puliti: `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, build `mou-wasm` per `wasm32-unknown-unknown`.

### Come si rilancia

```text
CARGO_INCREMENTAL=0 cargo test -p mou-core --release --test flounce_probe -- --ignored --nocapture --exact abito_44
FLOUNCE_POSE=true|grow  FLOUNCE_TIE=chain|three  FLOUNCE_STEP_MM=18  FLOUNCE_SHOTS=0
```
Test: `ruota_38`, `ruota_44`, `ruota_54`, `abito_38`, `abito_44`, `abito_54`. Ogni corsa stampa una riga `ROW`. Circa 3 minuti l'una.
