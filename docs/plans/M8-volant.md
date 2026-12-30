# M8 — Volant a cascata

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Il volant è il primo pezzo di tela che non nasce da una zona del corpo: un anello aperto il cui bordo interno è lungo quanto la linea a cui si cuce. Il bordo esterno è più lungo e cade a onde. Promesso in `docs/PLAN.md` riga 135, rimandato dalla M3.

## 1. Scelte per l'utente (senza risposta si procede con il consiglio)

1. **Dove si cuce.** Consiglio: su un bordo libero (orlo, scollo, fondo manica) e lungo una cucitura già esistente (la vera "cascata", in verticale). La cucitura entra solo se la sonda T2 passa il caso a tre strati; altrimenti la prima versione ha solo i bordi. Mai in mezzo a un pezzo.
2. **Spirale o anelli.** Consiglio: anelli uguali cuciti in fila ("tagliare 3"), niente spirale. L'onda è uguale lungo tutta la linea, il pezzo entra nel foglio, si taglia senza sbagliare. La spirale resta per dopo.
3. **Orlo esterno.** Consiglio: orlino arrotolato fisso di 5 mm. Un orlo largo su una curva così non si piega.
4. **Taglie.** Consiglio: stessa altezza e stessa ricchezza a ogni taglia. Cambia quanto anello serve, quindi il numero di anelli può cambiare (orlo della gonna a ruota: 5 alla 38, 6 alla 44 e alla 54). In stampa annidata va per gruppi di taglie, come il cinturino (D189).
5. **File.** Campo nuovo e facoltativo `flounces`. Una versione vecchia dell'app rifiuta un file che lo contiene, come per la patta (D209). È costoso da cambiare dopo: serve un sì prima di andare su `main`.
6. **Costo.** Consiglio: un solo volant per capo, altezza 50–150 mm, ricchezza ×1,5–×3, al più circa 600 vertici. Budget suo, uguale a quello dell'abito: 8 ms.

## 2. Che cosa vede chi non sa cucire

- Tocca un orlo o una cucitura, sul corpo o sul tavolo. Accanto a «Cerniera» e «Spacco» c'è «Volant».
- Lo accende: il volant appare subito addosso e cade. Sul tavolo compaiono gli anelli.
- Due maniglie, nessuna finestra: una tira l'altezza (mm), l'altra la ricchezza (poco, medio, molto). L'anteprima segue il dito.
- Se non si può, una frase dice perché: "qui c'è già il cinturino", "linea troppo corta: almeno 15 cm".
- Nel PDF: pezzo "Volant, tagliare N", freccia del drittofilo, tacche, e i passi in «Come si cuce».

## 3. Geometria (mm, f64)

- `L`: lunghezza cucita della linea di attacco, somma dei suoi tratti (un tratto per ogni bordo di pezzo che la linea tocca), dopo aperture e arricciature.
- `w`: altezza, 50–150, parte da 80. `f`: ricchezza = bordo esterno / bordo interno, 1,5–3, parte da 2.
- Raggio interno `r = w / (f − 1)`, mai sotto 35 mm: sotto, il margine interno non si cuce. Se serve, la ricchezza si abbassa e la frase lo dice.
- Angolo totale `θ = L / r`. Un anello aperto con un taglio lungo il raggio copre al più `θmax = 2π − 2g`, con `x = r − 10` e `g = atan(10 / x) + asin(2 / √(x² + 10²))`, perché tra i due margini del taglio restino 4 mm di carta. *(Corretto in T1: il piano diceva `2·(10 + 2)/r`, misurato sulla linea di cucitura. I margini però si avvicinano di più in fondo al margine interno, 10 mm più vicino al centro: con `r` = 35 si sovrapponevano di circa 2 mm.)*
- Numero di anelli `n = ceil(θ / θmax)`, tutti uguali di forma, ognuno di angolo `θ / n`. Sotto `θmax`: un solo settore. *(Precisato in T1: una giunta a meno di 1 mm da una cucitura del capo va sulla cucitura, quindi gli anelli possono differire di 2 mm al più. Le tacche sono diverse da un anello all'altro, perché le cuciture del capo cadono in punti diversi: si stampano come «1 di 3», «2 di 3», non come un pezzo solo da tagliare 3 volte.)*
- Se il diametro `2·(r + w + 5)` non entra nel foglio A0, `θmax` scende a quello che entra, anche girato di un quarto. *(T1: succede solo ai volant più larghi; con `w` = 150 e `f` = 1,5 l'anello è largo 910 mm e il foglio ne dà 811, ma girato entra ancora per 4,89 rad, 280°.)*
- Il bordo interno è diviso nei tratti della linea: tacca a ogni passaggio di cucitura del capo e ogni 100 mm, alla stessa frazione dei due lati.
- **Drittofilo:** lungo il raggio a metà di ogni settore. Le estremità finiscono in sbieco: è questo che fa la cascata, ed è uguale in ogni anello.
- **Margini:** interno 10 mm con intagli segnati ogni 20 mm al più, 15 con `r` = 80 e 10 con `r` = 35 *(T1: tra due intagli la cucitura resta un arco, a `p²/8r` dal dritto; a 20 mm su `r` = 35 sono 1,4 mm, una grinza; il passo la tiene entro 0,5: `snip_step_mm`)*; tagli lungo il raggio 10 mm; esterno 5 mm; estremità libere 5 mm.
- **Punta** *(dopo T7)*: in una cucitura un estremo che non arriva a un orlo nasce dalla cucitura, alto `w · t(2 − t)` con `t = s / 2w`: 45° in punta. All'orlo resta dritto. Vedi `mou_pattern::flounce`, «A tapered end».
- **Taglie 38–54:** `r` e `w` fermi, cambia `θ`, quindi l'angolo dei settori e a volte `n`.

**Fuori dalla prima versione, detto chiaro:** spirale; volant arricciato (bordo interno più lungo della linea); doppio volant; linea disegnata in mezzo a un pezzo; giunte spostate lontano dalle cuciture del capo; fodera del volant.

## 4. Come si cuce (passi nel PDF e nell'app)

1. Cuci gli anelli in fila lungo i tagli, diritto contro diritto. Stira i margini aperti.
2. Fai l'orlino di 5 mm sul bordo esterno e sulle estremità libere.
3. Intaglia il margine interno sui segni (ogni 1–2 cm), senza arrivare alla cucitura: così il bordo si stende dritto.
4. **Su un bordo:** appunta il bordo interno al bordo del capo, tacca su tacca, e cuci a 1 cm. Stira i margini verso il capo.
5. **In una cucitura:** imbastisci il volant sul diritto del primo pezzo, poi cuci la cucitura con il volant in mezzo. Questo passo viene prima di quella cucitura (regola d'ordine, come per la cerniera, D177).

Dove c'è il volant: l'orlo del capo diventa margine di 1 cm; cinturino e paramontura sullo stesso bordo sono esclusi con un motivo (come D185). Se il bordo ha un'apertura (cerniera, spacco, centro aperto), il volant parte e finisce lì.

## 5. Dato e comando

```rust
// mou-core/src/flounces.rs — dato sorgente, salvato
pub struct Flounce { pub on: CurveId, pub depth_mm: f64, pub fullness: f64 }
pub struct Flounces { /* per linea crescente, al più uno per capo */ }
// command.rs
Command::SetFlounce { curve: CurveId, flounce: Option<FlounceSpec> } // inverso: il valore di prima
```
`Document.flounces` con `serde(default, skip_serializing_if)`. Anelli, contorni, mesh e posa sono derivati e non si salvano. I tipi TypeScript si generano.

## 6. Simulazione

**Mesh.** Ogni anello è un `PatternPiece` (settore aperto) passato a `mesh_piece` con il passo di 15 mm e il drittofilo del settore. I segmenti del bordo interno sono quelli del bordo del capo a cui si cuce, presi da `edge_counts`.

**Posa senza incroci.** Il volant nasce "chiuso" e cresce con il meccanismo che c'è già (D61, `Metric`, 1,5 s): è la via della gonna a ruota.
- *Su un bordo:* è il capo che continua oltre il suo bordo. La riga `j` sta a `j × 15 mm` lungo la tangente del capo verso fuori. Dove entra nel corpo è spinta fuori dal campo.
- *In una cucitura:* è una pinna dritta sulla normale del capo, inclinata di 30° verso dietro, così cade sempre dalla stessa parte.
- In partenza ogni riga è lunga `L`: la metrica di partenza è compressa di `r/(r + d)` e crescendo apre le onde. Il conto esatto degli incroci (`cross::crossings`) deve dare zero nella posa.

**Cucitura.** Il vertice `k` del bordo interno si lega al vertice `k` di un solo lato del capo (`Link`, `rest1 = 0`). In una cucitura i tre vertici sono legati a catena: volant–A, A–B. Entra nelle classi saldate, quindi il contatto lo esclude da solo. Nessun cardine attraverso questo attacco: il volant pende libero.

**Contatto.** Quello di oggi (V3, 16 posti), volant compreso. Il bordo esterno del volant è il nuovo bordo libero, senza nastro.

**Se il budget salta, nell'ordine:** 1) tetto più basso (altezza 120, ricchezza ×2,5); 2) solo sui bordi, non nelle cuciture; 3) passo di 18 mm nel solo volant, se la sonda dice che resta fermo; 4) volant solo nel cartamodello e disegnato addosso come una striscia. Quest'ultima è una sconfitta: va detta all'utente.

## 7. Che cosa può far fallire l'approccio

- La crescita da una metrica così compressa (fino a un terzo) può fare grinze piccole invece di onde larghe, o incrociare il volant con sé stesso mentre si apre.
- Due falde libere a contatto sono il caso che non si fermava (note AC-T02, "Problema 1"): il volant può ondeggiare oltre il tempo di riposo.
- Alla ricchezza ×3 le pieghe possono superare i 16 posti della lista del contatto.
- `Seam` ha due lati soli: il terzo strato chiede una via accanto alla tabella. Se `Loops` o il nastro dell'orlo si rompono quando un orlo diventa cucitura, l'orlo sotto il peso del volant si allunga.
- `gpu/sim_abito_fall` è a 7,0 ms su 8: un volant da 500 vertici vale circa +10%.
- Con `r` = 35 mm e passo 15 mm il mesher può dare triangoli stretti sul bordo interno.

## 8. Task

| # | Task | Dipende da |
| --- | --- | --- |
| T1 | Geometria 2D del volant | — |
| T2 | Sonda: un volant fatto a mano su gonna e abito | — |
| T3 | Dato, comando, file | scelta 5 |
| T4 | Volant nella scena del cartamodello | T1, T3 |
| T5 | PDF e passi di cucitura | T4 |
| T6 | Posa e attacco nel solutore | T2 passata |
| T7 | Volant nella scena addosso | T4, T6 |
| T8 | Interfaccia | T3, T4 |
| T9 | Golden, esempi, prova in tela | T5, T7 |
| T10 | Revisione | tutti |

T1 e T2 partono insieme stasera, circa 90 minuti l'uno, senza risposte dell'utente. T3 può partire sul branch; non va su `main` senza il sì.

**T1 — `crates/mou-pattern/src/flounce.rs`** (più `lib.rs`, `benches/`, `benches/budgets.json`: `pattern/flounce` 0,05 ms)
```rust
pub struct FlounceInput<'a> { pub stretches_mm: &'a [f64], pub closed: bool,
    pub depth_mm: f64, pub fullness: f64, pub sheet_mm: DVec2 }
pub struct FlouncePart { pub angle: f64, pub from_mm: f64, pub len_mm: f64 }
pub struct FlouncePiece { pub radius_mm: f64, pub depth_mm: f64, pub fullness: f64, /* parts, notches */ }
pub enum FlounceError { Spec, NoLength, TooShort, TooLong, DoesNotFit }
pub fn flounce(input: &FlounceInput<'_>, out: &mut FlouncePiece) -> Result<(), FlounceError>;
impl FlouncePiece {
    pub fn parts(&self) -> &[FlouncePart];
    pub fn outline(&self, part: usize, out: &mut PatternPiece); // bordo interno diviso nei tratti
    pub fn at(&self, part: usize, along_mm: f64, across_mm: f64) -> DVec2;
    pub fn grain(&self, part: usize) -> DVec2;
    pub fn notches(&self, part: usize) -> &[FlounceNotch]; // con il punto del capo che ci va
    pub fn margin_mm(&self, part: usize, edge: usize) -> f64;
    pub fn snip_step_mm(&self) -> f64;
}
```
Test:
- proptest: la somma dei bordi interni è `L` entro 0,01 mm, tratto per tratto;
- bordo esterno = `f × L` entro lo 0,1%;
- ogni settore con i suoi margini non si sovrappone a sé stesso (predicati `robust`) ed entra nel foglio;
- `r ≥ 35`; stessi byte a parità di ingresso; zero allocazioni a regime;
- taglie 38–54 su tre lunghezze vere (orlo della gonna, fianco dell'abito, scollo): `n` e angoli attesi scritti a mano.

**Per T4:** i tratti vanno dati nell'ordine del cinturino (`s` di `band.rs`): da sinistra a destra con il volant sopra la linea, quindi da destra a sinistra per un orlo visto dritto. Nell'altro ordine le tacche finiscono dal lato sbagliato.

**T2 — `crates/mou-core/tests/flounce_probe.rs`** (test `#[ignore]`, nessun file di `src/` toccato)
- Parte dall'attrezzo di `touch_probe.rs` (`tests/sim_garment`, `sim_probe`). Il settore è scritto a mano nel test (venti righe): non aspetta T1.
- Due casi alle taglie 38, 44, 54, in Tela: `gonna-ruota` con volant sull'orlo (80 mm, ×2) e `abito` con volant su 500 mm della cucitura del fianco (tre strati).
- Misure e soglie:
  - P1: posa con zero coppie incrociate;
  - P2: fermo (D81) entro 10 s, con zero coppie a riposo;
  - P3: attacco aperto al più 1,0 mm; cuciture del capo non peggiori di 0,2 mm;
  - P4: orlo e vita del capo spostati meno di 3 mm rispetto al capo senza volant;
  - P5: almeno 3 creste per anello sul bordo esterno, lungo almeno il 98% del taglio; immagini in `out/prove/M8-volant/sonda/`;
  - P6: vertici e triangoli in più, candidati del contatto per vertice (massimo e 99°), tempo a passo contro il capo senza volant (soglia +15%).
- Varianti ammesse: due pose (compressa che cresce; a forma vera, scostata) e due legature (catena; tre coppie).
- **Regola d'arresto:**
  - 90 minuti di orologio;
  - non si toccano solutore, shader, soglie e costanti del prodotto;
  - se P1 fallisce con tutte e due le pose, o il capo esplode (NaN, o oltre 5 m/s dopo la crescita) con tutte e due le legature: stop, numeri, nessun rimedio tentato;
  - se l'attrezzo non accetta un pezzo in più senza toccare `src/`: stop a 20 minuti, dicendo quale porta pubblica manca;
  - se passa solo il caso dell'orlo: si dice, e la prima versione esce con i soli bordi.

**T3 — `mou-core/src/{flounces.rs, doc.rs, command.rs, history.rs, file.rs}`.** Test: comando e inverso; file con e senza volant; `file_forever` invariato per i file vecchi; limiti rifiutati con un motivo.

**T4 — `mou-core/src/scene/flounces.rs`**, agganci in `scene/pattern.rs`, `bands.rs`, `nest.rs`, `update.rs`.
```rust
pub struct GarmentFlounce { pub curve: CurveId, pub piece: FlouncePiece, pub host: Vec<FlounceHostEdge>, pub in_seam: bool }
pub struct FlounceSet { /* flounces(), cuts(), why_not() */ }
```
Test: lunghezza del bordo interno contro quella del capo sotto 1 mm a nove taglie; esclusioni con motivo; tela da comprare; gruppi di taglie nell'annidato; senza volant ogni vista resta uguale al byte.

**T5 — `mou-io/src/pdf/flounce.rs`.** Test: testo dei passi nei due casi; l'ordine "volant prima della cucitura"; PDF A4 e A0 senza volant identici al byte.

**T6 — `mou-sim/src/{sew.rs, place.rs}`**, con la variante che ha vinto in T2.
```rust
pub struct Attach { pub piece: u32, pub edge: u32, pub to_piece: u32, pub to_edge: u32, pub reversed: bool }
pub fn sew_attached<M: Borrow<SimMesh>>(pieces: &[SewPiece<'_>], meshes: &[M], seams: &[Seam],
    attached: &[Attach], out: &mut Sewing);
pub enum FlouncePose { Beyond, Fin { lean_deg: f32 } }
pub fn place_flounce(input: &FlounceInput3<'_>, ws: &mut PlaceWorkspace, out: &mut Placed) -> Result<(), PlaceError>;
```
Test: nessuna coppia scritta due volte; `sew_attached` senza attacchi dà i byte di `sew`; proptest sulle classi saldate; posa con zero incroci su reticoli curvi; zero allocazioni; `Loops` con un orlo che diventa cucitura.

**T7 — `mou-core/src/scene/drape.rs`** (`Slot` con `SlotId { Piece(PieceId), Flounce(u32) }`, fase di posa dopo i pezzi del capo), `scene/trim.rs`, `engine/garment.rs`.
Test:
- i 13 golden senza volant danno gli stessi byte;
- `gonna-volant` e `abito-volant` a nove taglie: fermi, zero incroci, attacco sotto 1 mm;
- trascinare la maniglia dell'altezza non ricostruisce i pezzi del capo;
- benchmark nuovi `scene/drape_build_abito_volant` (150 ms) e `gpu/sim_abito_volant_fall` (8 ms).

**T8 — `apps/web`**: chip «Volant», due maniglie, frase del motivo. Test e2e `flounce.spec.ts`. Nessuna geometria nella UI.

**T9 —** `tests/golden/gonna-volant`, `tests/golden/abito-volant` (differenza delle cuciture sotto 1 mm), esempi, PDF in `out/prove/M8-volant/`, riga in `docs/PROGRESS.md` sotto "Prove in tela da fare".

## 9. Chiusura

Tutti i controlli verdi (`node scripts/check.mjs`, `bench` a Mac fermo), revisione senza problemi gravi, decisioni da D210 in poi in `docs/DECISIONS.md`. La prova in tela del volant è quella che dice se il margine interno con gli intagli si cuce davvero.
