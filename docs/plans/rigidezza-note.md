# Note di lavoro — Rigidezza di cuciture, orli e cerniera (2026-12-23/24, D175)

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Richiesta: nella realtà una cucitura, un orlo piegato e soprattutto una cerniera reggono la forma;
nel simulatore non cambiava nulla, e sul dietro dell'abito in tela e seta la gonna faceva una
piega proprio sulla cerniera e la nascondeva.

## Che cosa si è trovato

**La cucitura non era "non più rigida": era un cardine libero.** `pack.rs` non metteva nessun
vincolo di flessione attraverso una cucitura ("a link joins two vertices, the cloth is free to
fold along it"), quindi piegare il capo lungo una cucitura non costava niente e tutte le pieghe
finivano lì. Misurato a riposo, taglia 44 (`stiff_probe`): l'angolo medio fra i due triangoli ai
due lati di una cucitura era 43–62° sull'abito, 45–50° sui pantaloni, **84–149° sulla ruota**
(0° = la stoffa prosegue dritta, 180° = ripiegata su sé stessa), con un decimo dei lati oltre
90–173°. In pianta si vede bene: i fianchi della gonna erano due pinne piatte lunghe 30 cm, e
il centro dietro una valle chiusa con la cerniera in fondo.

## Che cosa è stato fatto

Tutto nei dati di flessione già caricati: nessuna passata, nessun buffer, nessun uniforme nuovo.

1. **Un cardine attraverso ogni cucitura** (`mou_sim::pack::pack_stiffened`, `seam_hinges`):
   dove i due estremi di un lato di bordo sono cuciti ai due estremi di un altro lato di bordo
   (o un estremo è lo stesso vertice: l'apice di una pince), i due triangoli fanno un cardine come
   gli altri, ognuno con le cotangenti della sua carta. Sta sui due estremi del primo lato e sui
   due vertici opposti. Vengono dopo i cardini dei pezzi, che restano gli stessi nello stesso ordine.
   - Il cardine legge lo scarto fra i due lati come una piega di `scarto / altezza` radianti: a
     riposo lo scarto è di decimi di millimetro (un grado). Una coppia che **parte** più lontana
     di `SEAM_HINGE_GAP_MM` = 3 mm non ha cardine, perché la chiuderebbe di colpo invece che nella
     rampa (D63). Cardini nuovi: abito 294 per 313 coppie cucite (220 fra due pezzi, 74 fra due
     bordi dello stesso pezzo, cioè le pince, che sul corpo partono chiuse), pantaloni 287,
     ruota 108.
2. **Ogni cardine vale tante volte la stoffa quanti strati ci sono** (`scene::trim::stiffness`,
   un numero per vertice; il cardine prende la media dei due estremi del suo lato). L'energia di un
   cardine è `½·k_bend·|Σ kᵢxᵢ|²`: la radice del fattore va nei pesi `Hinge::k` e il solutore
   corregge come con una cedevolezza `α̃/s`, senza saperlo (`a_factor_is_a_fabric_that_many_times_as_stiff_to_bend`
   lo controlla sul solutore di riferimento: 0,00003 mm di differenza contro 0,05 mm di effetto).
   Sono **rapporti**, uguali per ogni tessuto: niente di ciò che si impacchetta dipende dal
   tessuto (D72), e cambiare tessuto continua a non ricostruire niente.

| Dove | Fattore | Larghezza | Conto |
| --- | --- | --- | --- |
| Cucitura | 2 | 10 mm per lato | margini aperti e stirati: due strati per lato, tenuti solo dalla cucitura |
| Orlo | 3 | 20 mm | doppia piega: tre strati |
| Scollo, giro, altri bordi finiti | 2 | 10 mm | paramontura o sbieco: due strati |
| Cerniera | 30 | 12,5 mm per lato | nastri e catena; la cerniera si sceglie per la stoffa: 30× vale 2,4 gf·cm²/cm in tela, 0,5 in seta, 24 in jeans |

Strati liberi di scorrere si piegano come `n` fogli (n volte uno); incollati come un foglio spesso
`n` (n³). In un capo sono tenuti lungo una sola riga di punti o una piega: si è preso `n`.
**Nessun valore è misurato**; le larghezze sono quelle della tela di prova, non i margini del documento.
Un vertice conta per la parte della sua cella (mezzo passo per lato) che cade nella striscia.

**Valori provati e scartati.**
- Orlo ×6 (strati accoppiati dal taglio fra piega e impuntura): onde appena più larghe, ma
  `corpetto-piega` 52 non si ferma più (limite di 1.290 passi; è il caso del vertice incastrato
  sotto il giro). Con ×3 si ferma a 648 passi (prima 1.000).
- Cerniera ×170 (catena N°3 con lunghezza di flessione stimata 70 mm, cioè 13 gf·cm²/cm in
  assoluto): stesse misure di ×30 entro un grado, e in seta la cerniera fa da stecca con due pieghe
  ai lati. Un valore assoluto vorrebbe poi un dato che dipende dal tessuto.

## Basta la flessione per la cerniera?

Sì, per quello che si vede. La piega che nascondeva la cerniera era una flessione **attraverso** la
cucitura (asse lungo la cerniera): la chiude il cardine nuovo. Le grinze orizzontali da
compressione lungo la cerniera sono flessione con l'asse di traverso: le frena la striscia a ×30
(svolta più brusca fra due passi della cerniera: abito in tela da 92° a 7°). Un vincolo di
lunghezza in più non è stato aggiunto. La cerniera segue ancora la curva della schiena (26 mm di
freccia su 531), com'è giusto.

## Spostare la cerniera non fa ricadere il capo

Il fattore della cerniera sta nei pesi dei cardini, quindi spostarla cambia il capo impacchettato.
`DrapeScene::finish` riconosce il caso (`Garment::same_but_stiffness`: tutto uguale tranne `Hinge::k`):
la revisione resta, cresce `stiff_revision`, il capo viene svegliato; `App` riscrive il solo buffer
dei cardini (`ClothState::write_hinges`) e il capo si assesta da dov'è, con le sue velocità.
Prova: `drape_stiff a_zip_moved_changes_only_how_stiff_the_hinges_are`, `gpu_state stiffer_hinges_…`,
`worn_zip a_zip_moves_without_a_new_garment` e `zip_pixels` invariati.

## Misure prima e dopo (taglia 44, a riposo nel prodotto)

Angolo medio attraverso le cuciture / attraverso la cerniera, gradi:

| | Tela | Seta | Jeans |
| --- | --- | --- | --- |
| abito, cuciture | 56,8 → 10,8 | 43,2 → 14,8 | 61,5 → 8,1 |
| abito, cerniera | 44,0 → 1,6 | 25,0 → 2,3 | 33,6 → 1,5 |
| pantaloni, cuciture | 47,0 → 11,5 | 49,9 → 11,9 | 44,7 → 10,3 |
| pantaloni, cerniera | 6,8 → 1,9 | 5,7 → 1,9 | 7,3 → 2,2 |
| gonna-ruota, cuciture | 142,3 → 21,4 | 83,7 → 24,0 | 148,8 → 8,2 |
| gonna-ruota, cerniera | 76,0 → 7,9 | 73,6 → 2,1 | 99,9 → 5,3 |

Lontano da cuciture, orli e cerniera i cardini piegano poco più di prima (media da 3,4–10,5° a
4,0–10,9°): le pieghe che stavano sulle cuciture ora stanno nella stoffa. La seta resta la più
mossa (6,1–10,9° secondo il capo, contro 4,0–6,2° del jeans). Sui pantaloni resta un lato di
cucitura a 145° (era a 169°). Tabelle intere in `out/prove/M8/rigidezza/misure-prima.txt` e `misure-dopo.txt`.

**Immagini** (`out/prove/M8/rigidezza/`, non in git; ogni file è *prima | dopo*): per capo e tessuto
`dietro`, `dietro-vicino`, `fianco`, `davanti`, `sotto` e `pianta` (dall'alto, 1 px = 1 mm: orlo nero,
cuciture blu, cerniera rossa). Da guardare per prime: `abito-tela-dietro-vicino`,
`abito-seta-dietro-vicino`, `gonna-ruota-jeans-dietro`, `gonna-ruota-tela-pianta`, `abito-tela-pianta`,
`gonna-ruota-seta-pianta`.

**Che cosa cambia a occhio.** La cerniera si vede dal collo al fermo, dritta (prima spariva
sotto la vita). La gonna non è più una sagoma piatta con le pinne ai fianchi: cade a cono, più
stretta di fronte e più profonda di fianco, con le godet distribuite. I pantaloni cambiano poco.

**L'orlo non fa onde più larghe: questo traguardo non è raggiunto.** Il conto delle onde è lo
stesso in tela e seta (ruota in tela 22 e 22, in seta 28 e 28; abito in seta da 32 a 24) e sale
in jeans (ruota da 14 a 21, abito da 14 a 22), perché le due pinne lunghe ai fianchi sono
diventate godet. In pianta (`gonna-ruota-tela-pianta`) ai fianchi la cucitura ora si arrotola
in un'ansa stretta e ai lati della cerniera ci sono due godet strette e profonde: diverso da
prima, non chiaramente più morbido. Tre strati su 20 mm sono poco più di una riga di maglia a
15 mm: non bastano a cambiare la lunghezza d'onda, e ×6 non fa fermare `corpetto-piega` 52.
Un orlo vero di una ruota, del resto, non cambia molto il numero delle godet: lo decide la stoffa.

## Controlli

- `drape_golden -- --ignored the_rest_without`: **90 casi su 90 fermi, zero coppie incrociate**
  (più lento: `corpetto-piega` 52 a 648 passi, `abito-lungo` 48 a 520; mediana 344).
- `drape_golden` (33 casi con le soglie di sempre): verde. Nessuna soglia toccata.
- `gpu_touch_abito the_dress_dragged`: **9 trascinamenti su 9 fermi**, zero incroci.
- `gpu/sim_abito_fall` (`headless --until-still`, spento e acceso alternati tre volte, macchina
  carica: media di carico 21–27): **95° 6,84 / 6,87 / 6,89 ms acceso** contro 7,21 / 7,22 / 7,28
  spento, su 8; mediana 5,3 contro 5,75. I cardini in più sono 294 su 14.521 e il capo, meno
  piegato, costa meno al contatto. Riposo simulato 3,97–4,08 s contro 3,83–3,85, su 5 (fermo
  dopo 376 passi contro 360).
- `sim/pack_stiffened_25k` (criterion, nuovo, tetto 20 ms come `sim/pack_25k` di cui prende il
  posto nella costruzione del capo): misurato solo a macchina molto carica (carico 42–49), due
  corse: 10,7 ms contro 11,2 di `sim/pack_25k`, poi 5,3 contro 4,8 (a macchina ferma `pack_25k`
  fa 1,9). Costa come `pack` più un decimo al massimo; **il valore assoluto è da rifare a
  macchina ferma**, e la linea di base della macchina non ha ancora la voce (`--update-baseline`).
- Capi senza trattamento: con tutti i fattori a 1 e nessuna cucitura i byte sono quelli di
  `pack_taped` (`pack_stiff with_every_factor_one_…`); con cuciture, i cardini dei pezzi sono
  identici al bit e quelli delle cuciture vengono dopo. `DRAPE_STIFF = false` ridà il capo di prima.

## Limiti

- I valori sono conti di strati, non misure. La profondità dell'orlo e la larghezza del margine
  sono costanti, non quelle scelte sul tavolo (come per il disegno delle cuciture, D161).
- Un bordo finito non pesa di più: solo la flessione. Un orlo vero pesa tre strati.
- La flessione quadratica non punisce le pieghe secche (l'energia satura a 180°): le pieghe che
  prima stavano sulle cuciture ora stanno accanto, ancora chiuse (fino a 165° in tela e seta; in
  seta c'erano già, fino a 169° sulla ruota). È il
  modello di flessione, non questo lavoro.
- Una coppia che parte oltre 3 mm non ha cardine: se un capo futuro posa una cucitura aperta, lì
  resta il cardine libero di prima.
- Cambiare la natura di un bordo senza cambiare la maglia (da orlo a cucitura) cambia solo i pesi:
  il capo non ricade, e il dato del disegno (`trim`) resta quello di prima fino alla prossima posa.
- `scene/worn_zip.rs` e `docs/plans/M8.md` ("Da T12") dicono ancora che la simulazione non sa
  niente della cerniera: non sono file di questo lavoro.

## Come si rifà

```text
MOU_STIFF_DUMP=<cartella> cargo test -p mou-core --release --test stiff_probe -- --ignored --nocapture
cargo test -p mou-sim --release --test pack_stiff
cargo test -p mou-core --release --test drape_stiff
```

Il "prima" è `DRAPE_STIFF = false` in `crates/mou-core/src/scene/drape.rs`.
