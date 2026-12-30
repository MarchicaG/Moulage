# M7 — Tessuti: note di resa (2026-12-22)

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

## Decisione: il rovescio è stoffa, non ombra (sostituisce il rovescio di M4-T25)

**Perché era scuro.** Era voluto: M4-T25 dava al rovescio solo luce ambiente al 70%, senza sole né
lucentezza, su un colore più grigio del dritto ("interno del capo, in ombra"). Non è mai stato
trasparente: la passata è opaca, scrive la profondità, `blend: None`. Su sfondo scuro quel grigio
senza ombreggiatura si leggeva come un buco, soprattutto nello spacco al fianco e nei teli del
dietro che si vedono dal davanti.

**Ora.** Il rovescio prende la stessa luce del dritto, dal suo lato, per `INSIDE_LIGHT` = 0,82, su un
colore del 12–22% più scuro; ha trama e lucentezza delle fibre, non il riflesso. Prezzo: l'interno di
una gonna visto da sotto è illuminato più del vero (non ci sono ombre portate). Il jeans vero ha il
rovescio più chiaro: qui resta più scuro, perché il lato si riconosca allo stesso modo su tutti.

## I cinque tessuti

`crates/mou-core/src/fabric_look.rs` è il solo punto dove un preset diventa `ClothStyle`: lucentezza
da `mou_sim::fabric::Look` (invariato; la seta alza la rugosità a 0,52, con 0,3 sembrava vinile),
colori e trama lì. Tela resta `ClothStyle::TELA`.

| Tessuto | Colore | Trama (`Weave`), ripetizione | Che cosa lo fa riconoscere |
| --- | --- | --- | --- |
| Tela | écru | `Plain`, 1,6 mm | fiammature corte e sottili (18 × 1,5 mm) nei due sensi |
| Jeans | indaco, trama chiara | `Twill`, 1,3 mm | saia a 60°, puntini di trama chiara, impuntura ocra |
| Seta | vino | `Satin`, 0,7 mm | riflesso anisotropo, più una luce larga di lato: strisce lungo le pieghe |
| Jersey | salvia mélange | `Knit`, 2,6 mm | maglia, bordo morbido |
| Lana | grigio flanella | `Herringbone`, 2,2 mm | strisce della spina, mélange, bordo morbido |

- **Il denim (rifatto il 2026-12-23).** Tre sopra, uno sotto: coste a 60° dalla trama, ognuna larga
  quattro fili di ordito; nel cavo tra le coste la trama chiara spunta a puntini, e da lontano resta la
  sua quota media. Le vecchie fiamme da 45 e 110 mm sulla gonna sembravano capelli: ora sono
  larghe 0,5–2 mm e lunghe al massimo 16. `ClothStyle::wear` schiarisce solo i rilievi accanto alle
  cuciture e lo spigolo dei bordi, a tratti; vale 0 per gli altri tessuti.
- Lana e jersey hanno il mélange più fine (macchie fino a 3,5 e 7 mm, prima 22 e 14), la seta non cambia.
- Le ripetizioni sono più larghe del vero (un filo di tela è circa 0,5 mm), per vedersi da vicino.
- I colori sono una scelta di resa: non sono nel documento e il formato `.mou` non cambia.
- **Ancoraggio.** Le coordinate sono quelle già sulla GPU (`ClothRest::uv`: trama, ordito in mm): il
  disegno segue il drittofilo e non scivola quando il capo si muove.
- **Sfarfallio.** Ogni disegno sfuma nella sua media quando la ripetizione scende da cinque a due
  pixel (derivate dello schermo); da lontano resta solo l'irregolarità larga dei filati.
- La luce di lato della seta (`SIDE_LIGHT_DIR`) esiste solo per i tessuti con `anisotropy` > 0.
- L'uniforme passa da 96 a 144 byte (192 con cuciture e orli), scritto solo quando cambiano tessuto o evidenziazioni.

## Cuciture e orli (2026-12-23)

**Che cosa si vede.** Ogni cucitura (pince, centro cucito, centro aperto, che la simulazione chiude) è
un solco con una lieve ombra. Ogni bordo libero è un ripiego: bordo arrotondato, riga di impuntura,
gradino dove finisce il doppio. La piega al centro non ha niente. Dal rovescio si vede lo stesso disegno.

**Il dato.** `crates/mou-core/src/scene/trim.rs`, 32 byte per vertice: vicinanza (64 mm meno la
distanza sul pezzo piano) e posto lungo il bordo, per quattro canali: due per le cuciture, orli, altri
bordi. I canali servono perché la distanza *da una sola linea* è lineare e dentro un triangolo si
interpola esatta; una distanza unica varrebbe zero su tutto il triangolo d'angolo. Due cuciture che fanno
angolo, o unite da un lato di triangolo che attraversa la stoffa, vanno in canali diversi; lo stesso per
due bordi liberi (i lati di una spallina stretta), con uno nel canale degli orli e il posto negativo. Orlo = bordo
libero con la stoffa sopra. Lungo una pince il posto è negativo: nessuna riga di punti accanto.
`RestVertex::pad` resta libero: `mou-sim` non cambia. Il buffer (`ClothTrimBuffer`) si scrive quando
cambia il capo, mai nel frame; nel file `.mou` non entra nulla.

**La chiusura.** Il solutore lascia tra i due lati una fessura di frazioni di millimetro, da cui si
vedeva il corpo a puntini. `SeamClosing` elenca i triangoli tra i due lati, solo per il disegno.

**Lo shader.** Rilievo sulla normale (pendenza in funzione della distanza) più ombra e filo. Un segno
più sottile del pixel si allarga e si attenua in proporzione: da lontano resta il peso medio.

| Tessuto (`TrimStyle` in `fabric_look.rs`) | Cucitura | Orlo / altri bordi | Filo |
| --- | --- | --- | --- |
| Tela | solco netto | 20 / 6 mm | tono su tono, chiaro |
| Jeans | solco e una riga a 3,5 mm per lato | 14 / 7 mm | ocra, 0,85 mm |
| Seta | appena visibile | 8 / 4 mm | del colore della stoffa |
| Jersey | morbida | 18 / 9 mm | tono su tono |
| Lana | larga, stirata | 30 / 7 mm | quasi nascosto |

**Limiti.** (1) La profondità dell'orlo è del tessuto, non quella del margine scelto sul tavolo.
(2) I canali sono due per famiglia: dove tre linee si toccano a due a due, due
restano nello stesso e lì l'impuntura può mancare. (3) Il bordo resta una superficie senza spessore: di taglio non si vede.

**Costi.** `scene/drape_build_abito`, prova alternata nello stesso momento: 9,33 ms senza, 9,47 con
(+1,5%); unità da 0,04–0,05 ms ciascuna, fetta peggiore 4,9 ms. `gpu/main`, abito 44, tre giri: 1280×720
0,058 → 0,074 ms; 2560×1600 0,138 → 0,168 ms.

**Costi del denim e delle trame più fini** (2026-12-23, prova alternata, mediana di tre giri). `gpu/main` con
`headless` (Tela): 1280×720 0,074 → 0,076 ms; 2560×1600 0,166 → 0,171. Jeans su 900×1000, letture singole:
figura intera 0,085 → 0,094, da vicino 0,176 → 0,207, trama a pieno schermo 0,194 → 0,228.
`scene/drape_build_abito` invariato entro il rumore (9,5–9,8 ms contro 9,7–10,3), fetta peggiore 4,9.
Confronti prima/dopo in `out/prove/M7/jeans/` (non in git).

**Prove.** `mou-core/tests/trim_golden.rs` (dato), `mou-core/tests/finish_pixels.rs` (filo sul centro
dietro e sull'orlo, non sulla piega; `MOU_FINISH_DUMP=<cartella>` scrive le viste),
`mou-render/tests/cloth_offscreen.rs` (posto, peso costante al variare del pixel). Immagini in
`out/prove/M7/cuciture/` (non in git).

## Tempi (`gpu/main`, abito 44 a riposo, Tela, `headless`, mediana di 120 frame, tre giri)

| Immagine | Prima | Dopo |
| --- | --- | --- |
| 1280×720 | 0,041 ms | 0,055 ms |
| 2560×1600 | 0,097 ms | 0,128 ms |

Budget 6 ms. Capo che riempie un'immagine 900×1000: singole letture tra 0,15 e 0,18 ms.

## Test

- `mou-core/tests/fabric_pixels.rs`: i cinque tessuti sull'abito distinti a coppie;
  `MOU_FABRICS_DUMP=<cartella>` scrive le viste. Immagini in `out/prove/M7/tessuti/` (non in git).
- `cloth_offscreen.rs`: le soglie sul rovescio cambiano per la decisione sopra (prima pretendevano
  ombra); nuovo `a_weave_finer_than_the_pixels_fades_into_its_mean`.
- `fabric_look.rs`: ogni colore dei pezzi, al peso del puntatore, si stacca da ogni tessuto.
