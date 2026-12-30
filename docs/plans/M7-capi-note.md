# M7 — Pantaloni e manica lunga: prove e note

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Domanda: il motore regge pantaloni alla caviglia e un corpetto con manica lunga al polso?
**Sì, tutti e due, alle nove taglie**, con una correzione in `mou-core` (il drittofilo, sotto).
Ricette in `crates/mou-core/tests/common/long_garments.rs`, prova e immagini con
`cargo run -p mou-core --release --example make_garments -- --prove DIR`, controlli in
`crates/mou-core/tests/long_garments.rs`. Tutto con gli edit del motore, agio 10 mm.

## Pantaloni: che cosa si è rotto e come

| Tracciato | Esito | Causa |
| --- | --- | --- |
| cuciture dritte ai lati, interno gamba dal punto cavallo | 38: davanti `Flipped`, niente PDF; 54: dietro `Tight` 14,1% | la piega dell'inguine resta sul davanti; tutto il polpaccio sul dietro |
| forca 35 mm davanti al punto cavallo | davanti 8,1 / 10,2 / 10,1%; dietro `NotOnFold`, niente PDF | il dietro ha un tratto del centro davanti, di default sulla piega: va messo a cucitura |
| gamba fino al ginocchio e orlo allungato | a seconda della taglia `HemCrossing` o "Addosso" `NotMeshed`; gamba a punta o a campana | l'orlo segue la direzione dell'ultimo tratto dei fianchi, che sul ginocchio converge o gira |
| cuciture morbide invece che tese | dalla 48–50 una cucitura in più e "Addosso" `NotMeshed` | probabile, non provata: la linea morbida dalla forca passa di poco la linea di mezzo |
| forca avanti, cuciture tese e girate dietro sul polpaccio, pince 180 mm | nessun avviso, ma alla forca i bordi tagliati di davanti e dietro finiscono a 1,5–2,2 mm l'uno dall'altro (`seam_ends_golden`, D152) | l'interno gamba lascia la forca di sbieco: angoli di 131° e 44° |
| **ricetta**: come sopra, con l'interno gamba dritto fino a 640 mm da terra | nessun avviso alle nove taglie, tira al più 11,0% (54), bordi entro la tolleranza | |

## Manica lunga

In un pezzo solo, con la cucitura sotto il braccio, la manica tira del 18,8 / 16,7 / 16,4% (`Tight`)
al gomito, che è piegato di 39°; con una pince al gomito 15,1 / 14,2 / 14,3%; con più agio
peggiora. In **due pezzi**, come la taglia un sarto, tira al più del 9,9%. La cucitura dietro passa
50° sotto la punta del gomito: sulla punta il sotto manica tira ancora del 14,6% alla 38; a 60° i bordi
tagliati al giro manica finiscono a 3,2 mm (38) e 2,7 mm (54), fuori dalla tolleranza di `seam_ends_golden`.

## Correzione: il drittofilo dei pantaloni (`scene/pattern.rs`, `grain_dir`, D156)

Con lo Specchio il drittofilo di un pezzo col centro cucito era la corda del centro (D50). Sui
pantaloni il centro gira sotto il cavallo: la corda è storta e la gamba usciva a 22° e più dal
drittofilo, un pantalone che si avvita. Una prima correzione guardava solo l'altezza della fine del
centro: dietro a 12–19°, e con la forca a 110 mm a 46–48°, con un salto durante il trascinamento.
Ora il drittofilo di una gamba è il suo asse, dal mezzo dell'orlo al mezzo del ginocchio, con pesi
continui su quanto il pezzo scende sotto il cavallo e su quanto lì è stretto. Alle taglie 38, 44 e 54:

| Capo | Gamba fuori dal drittofilo |
| --- | --- |
| pantaloni, forca a 0 / 35 / 70 / 110 mm; tuta; Specchio spento | al più 1,2° |
| pantaloncini, orlo a 400 mm da terra | al più 3,1° |
| pantaloncini, orlo a 520 mm da terra | al più 4,6° (dietro, 54) |

Uno slip, senza gamba, resta all'alto del corpo, e allungandolo fino a pantaloncino il drittofilo gira
al più di 1,2° ogni 10 mm. Costa carta: alcune taglie prendono un foglio in più.

## Mano e piede

Chiusi, gli orli sono 237 mm (gamba) e 185 mm (manica). Il manichino chiede 245 mm (tallone–collo del
piede) e 187 mm (nocche, pollice piegato; 241 con il pollice), ma è piccolo di piede: una donna ne
chiede 300–320. La gamba era quindi aperta ×1,45, 344 mm alla 44; dal terzo giro cade dritta e l'orlo è
382–439 mm senza aprirlo. La manica resta a ×1,3, 241 mm. Il test somma gli orli dei pezzi come si stampano e chiede almeno 330 mm alla gamba.

## Da decidere o riferire (non corretto)

- **Centro sotto il cavallo sulla piega di default** (`pieces.rs`, `CentreKind::default_for`): chi
  traccia pantaloni ha il centro "sulla piega" e lo cuce con «Cuci il centro» (un comando, un Annulla). Correzione
  possibile: cucitura di default quando il centro arriva alla forca. Non fatta: D157. Già segnalato in `docs/reviews/M3-b-1.md`, punto 1.
- **Allungare l'orlo di una gamba** (`crates/mou-pattern/src/hem.rs`) è fragile: vedi la terza riga della
  tabella. Chi traccia pantaloni al ginocchio e tira giù l'orlo ci arriva subito. Da dare a `geometra`.
- **`NotMeshed`** con le linee morbide della gamba: causa non trovata.
- Il davanti ha tessuto da vendere all'inguine (avanza 17–22%): morbido, non un avviso. Dal terzo giro non
  si raccoglie più alla forca.
- L'apertura per infilare i pantaloni non è stata controllata: la ricetta non ne segna una.
- Alla 54, in "Addosso", all'interno coscia si vede uno scalino, uguale nelle varianti provate: non indagato.

## Secondo giro: tuta e abito lungo

- **Tuta**: regge al primo tracciato, alle nove taglie. Il cavallo segue il corpo con 10 mm di agio:
  se ci si riesce a sedere lo dice solo la tela.
- **Abito lungo**, tre tracciati:
  1. mezza ruota in quattro teli (45°): si cuce e cade, ma dalla 46 il telo non entra in A0 (`TooLarge`);
  2. mezza ruota in otto teli, con le pinces della vita continuate come cuciture: `HemCrossing`.
     L'orlo si allunga prima di aprirsi a ventaglio, e un telo stretto i cui lati si avvicinano si incrocia
     in 800 mm. Spostando verso il fianco il piede delle cuciture regge solo in una finestra di pochi
     millimetri (a +3 falliscono 38 e 40, a +6 la 38 e la 54, a +9 tutte). Scartato: è anche più carta (5 A0);
  3. **ricetta**: quattro teli a 38° (152°), senza avvisi alle nove taglie; entra in A0 anche con agio
     20. A 40° no (dalla 52, con agio 20).
- Da dare a `geometra`: in `crates/mou-pattern` l'incrocio dell'orlo si giudica prima dell'apertura a ventaglio,
  così un telo che da aperto sarebbe giusto viene rifiutato.
- Con agio 20 il davanti del corpetto alla 38 tira del 12,2% (avviso).

## Terzo giro: la gamba che cade dritta (D164)

Due difetti visti addosso: uno spigolo al ginocchio, da cui la gamba si allargava di colpo, e pieghe raccolte
sotto la forca. Cause cercate cambiando una cosa alla volta. "Spigolo" è la svolta più grande del profilo esterno,
in gradi, letta con corde di 100 mm; "pieghe" è quanto è piegato il tessuto davanti al cavallo, in 1/m
(`tests/common/leg_shape.rs`; una coscia liscia ne ha 10–12). Pantaloni, taglie 38 / 44 / 48 / 54:

| Che cosa cambia | Spigolo | Pieghe |
| --- | --- | --- |
| ricetta di prima | 15 / 17 / 23 / 25 | 31 / 18 / 29 / 24 |
| orlo non aperto | 14 / 15 / 19 / 20 | 17 / 16 / 28 / 29 |
| cuciture dritte ai lati, orlo aperto | 13 / 14 / 18 / 15 | 33 / 21 / 34 / 38 |
| cuciture dritte e orlo non aperto | 17 / 20 / 24 / 24 | 21 / 16 / 17 / 23 |
| solo le gambe dritte nel motore, orlo non aperto | 3 / 3 / 4 / 4 | 18 / 19 / 21 / 24 |
| solo l'inguine riempito, orlo non aperto | 14 / 16 / 20 / 22 | 14 / 12 / 18 / 20 |
| **gambe dritte, inguine riempito, cuciture dritte, orlo non aperto** | 3 / 3 / 2 / 8 | 13 / 16 / 20 / 17 |

- **Ginocchio.** Non è l'apertura dell'orlo (toglierla lascia lo spigolo) né il giro della cucitura dietro il polpaccio.
  È la superficie di lavoro: con l'agio stava a distanza costante dal corpo, quindi i lati del pezzo rientravano al
  ginocchio e uscivano al polpaccio (19–28° sul tavolo, a ogni taglia). `spread` li gira come pezzi rigidi: nessuna
  apertura li raddrizza. Colpiva chiunque tracciasse una gamba.
- **Cavallo.** La piega dell'inguine è più stretta di quanto un tessuto possa seguire: tracciato lì dentro, il davanti
  ha tessuto in più, e la posa di partenza attraversa sé stessa (fino a 30 coppie dalla 46 in su).
- **Correzione**, in `mou_mesh::body::legs`, dopo l'agio: gamba dritta (il filo teso più stretto che la contiene, in ogni
  direzione attorno al suo asse) e solchi dell'inguine riempiti. Nessun campo nuovo nel file.
- **Ricetta**: cuciture dritte ai due lati, forca a 35 mm, orlo a 110 mm da terra non aperto.

| Alle nove taglie | Prima | Dopo |
| --- | --- | --- |
| spigolo sul tavolo | 19–28° | al più 1,7° |
| spigolo addosso, pantaloni / tuta | 15–25° / 18–26° | 2–8° / al più 2,7° |
| pieghe al cavallo, pantaloni / tuta | 18–34 / 30–41 | 10–20 / 15–18 |
| tira al più, pantaloni / tuta | 11,0% / 11,0% | 10,2% / 10,7% |
| passi per fermarsi, pantaloni / tuta | 208–272 / 192–264 | 272–368 / 320–400 |

**Scartate.** Prolungare la forma sartoriale alle gambe (cambia il corpo disegnato in tutta l'app); ponte intero
sull'inguine (il davanti tira 14–25%); pantaloncino con l'orlo allungato (fragile, vedi `M7-orli-note.md`: la
proposta di una scelta per linea resta aperta, è un campo nuovo).

**Resta.**

- **La caduta dei pantaloni è vicina al limite.** Con le gambe morbide i due interni coscia si toccano, e dalla 48 in su il
  contatto a volte trema di un decimo di millimetro senza spegnersi: il capo sembra fermo ma arriva ai 1290
  passi di D94c. La ricetta si ferma da sola alle nove taglie, ma è stata scelta tra varianti vicine (forca da 15 a 60
  mm, inizio della gamba, dose del riempimento) di cui quasi tutte hanno una o due taglie su nove che non si
  fermano. Succederà quindi a chi traccia i suoi pantaloni. È del solutore (`mou-sim`), non della forma.
  *Sera del 2026-12-23:* con la posa pulita e il contatto nuovo le nove taglie della ricetta si fermano a 288–392
  passi; le varianti vicine non sono state riprovate.
- ~~Dalla 50 in su la posa di partenza si attraversa ancora al cavallo (4–14 coppie): l'attesa di D159 le scioglie.~~
  **Corretto la sera del 2026-12-23 (D170):** la posa di pantaloni e tuta è pulita alle nove taglie.
- ~~**Peggiorato: a riposo il tessuto si attraversa al cavallo**: 40 coppie alla 48 e 7 alla 50, nei pantaloni e
  nella tuta, e 7 nella tuta alla 54.~~ **Corretto (D170): zero coppie alle nove taglie, tutti fermi da soli**
  (pantaloni 288–368 passi, tuta 328–392). Non era la forma delle gambe: alla 48 la posa metteva i due interni
  coscia 0,5 mm l'uno dentro l'altro (la superficie di lavoro sta a 1,5 mm dal mezzo, l'offset è 2), in modo
  speculare al bit, che il conto esatto non vede; dalla 50 il davanti partiva incrociato nella piega dell'inguine
  e nei tre passi di attesa del contatto i due dietro si attraversavano. Cause, misure e correzione in
  `docs/plans/autocollisione-note.md`, "Il cavallo e il riposo dopo la presa". Controllo non ignorato:
  `drape_golden the_legs_do_not_cross_at_the_crotch`.
- Alla 54 il tessuto poggia sul collo del piede.
- Le gambe divergono perché il corpo sta a gambe aperte: è la posa, non il taglio.
