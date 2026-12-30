# Tessuti riconoscibili (fisica, fase A)

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Scopo: guardando lo stesso capo in due tessuti si capisce quale è quale, e il capo in un
tessuto è lo stesso sia lasciato cadere sia cambiando tessuto. Nessuna dipendenza nuova.

- **T1 Misura** (`crates/mou-core/tests/wheel_probe.rs`): anche Lana e Jersey, anche `abito`.
  Per ogni tessuto creste dell'orlo, incroci, area racchiusa, caduto da capo e cambiato
  dalla Tela. 5 tessuti × 2 capi × 2 modi, ripetibile.
- **T2 Cambio di tessuto** (`Engine::refresh_fabric`), **fatto il 2026-12-27 (D201)**: riparte
  dalla posa invece di svegliare la tela com'è. Chiuso se, a taglia 44 su ruota e abito, la
  distanza da una caduta nuova è ≤0,1 mm in ogni tessuto e il tempo simulato fino al riposo non
  supera quello di una caduta nuova dello stesso tessuto. Corregge M4-T23. Si perde la posizione
  data tirando il capo.
- **T3 Prova di Cusick** (`crates/mou-sim/tests/fabric_presets.rs`, oracolo CPU): drappeggio
  di ogni tessuto, intervalli dalla letteratura con la fonte, ripetibile entro 1%.
- **T4 Taratura** (solo `fabric.rs`, la Tela non si tocca): area dell'orlo Jeans > Tela >
  Lana > Seta, ogni passo almeno 5%.
- **T5 Tenuta**, **misurata il 2026-12-27, manca il benchmark**: 4 tessuti × 13 capi × 38/44/54 fermi entro 1290 passi, zero incroci,
  cuciture ≤1 mm, `gpu/sim_abito_fall` ≤8 ms.
- **T6 Confronto**: foglio prima e dopo, tutti nello stesso grigio, più uno a colori; build.

Ordine: T1; T2 e T3 insieme; T4; T5; T6.

Dopo, con una scelta dell'utente: agio tenuto sulla spalla del monospalla; forma dei fianchi
del manichino alla 54. Più avanti le misure di tessuti veri (ritagli, bilancia, righello).

## Misure di T1, rifatte dopo T2 (2026-12-27)

`cargo test -p mou-core --release --test wheel_probe -- --ignored --nocapture the_fabrics`

Taglia 44, parametri del prodotto, sulla GPU. Le righe dei caduti sono uguali, cifra per
cifra, prima e dopo T2. *Caduto*: dalla posa, già in quel tessuto. *Cambiato*: caduto in Tela fino al riposo, poi
cambiato (per la Tela non c'è). Area: quella chiusa dall'orlo visto dall'alto. Tempo: simulato, dall'ultima
posa. Distanza: tra lo stesso vertice nei due modi. Nessun caso si è arreso.

| Capo | Tessuto | Modo | Creste | Incroci tela-tela | Area, cm² | Riposo, s | Distanza media / massima, mm |
|---|---|---|---|---|---|---|---|
| gonna-ruota | Tela | caduto | 6 | 0 | 1274,5 | 6,00 | |
| gonna-ruota | Jeans | caduto | 6 | 0 | 1399,6 | 6,13 | |
| gonna-ruota | Jeans | cambiato | 6 | 0 | 1399,6 | 6,13 | 0,00 / 0,0 |
| gonna-ruota | Seta | caduto | 9 | 0 | 1032,5 | 6,53 | |
| gonna-ruota | Seta | cambiato | 9 | 0 | 1032,5 | 6,53 | 0,00 / 0,0 |
| gonna-ruota | Jersey | caduto | 10 | 0 | 963,3 | 5,73 | |
| gonna-ruota | Jersey | cambiato | 10 | 0 | 963,3 | 5,73 | 0,00 / 0,0 |
| gonna-ruota | Lana | caduto | 9 | 0 | 1088,6 | 5,60 | |
| gonna-ruota | Lana | cambiato | 9 | 0 | 1088,6 | 5,60 | 0,00 / 0,0 |
| abito | Tela | caduto | 7 | 0 | 1278,6 | 6,53 | |
| abito | Jeans | caduto | 7 | 0 | 1381,4 | 6,53 | |
| abito | Jeans | cambiato | 7 | 0 | 1381,4 | 6,53 | 0,00 / 0,0 |
| abito | Seta | caduto | 9 | 0 | 1098,6 | 6,13 | |
| abito | Seta | cambiato | 9 | 0 | 1098,6 | 6,13 | 0,00 / 0,0 |
| abito | Jersey | caduto | 12 | 0 | 988,7 | 6,27 | |
| abito | Jersey | cambiato | 12 | 0 | 988,7 | 6,27 | 0,00 / 0,0 |
| abito | Lana | caduto | 7 | 0 | 1052,5 | 5,20 | |
| abito | Lana | cambiato | 7 | 0 | 1052,5 | 5,20 | 0,00 / 0,0 |

Tessuti a due a due, caduti da capo (area del secondo rispetto al primo; distanza media):

| Coppia | gonna-ruota | abito |
|---|---|---|
| Tela, Jeans | +9,8%; 7,7 mm | +8,0%; 5,4 mm |
| Tela, Lana | −14,6%; 19,9 | −17,7%; 11,7 |
| Tela, Seta | −19,0%; 20,9 | −14,1%; 27,1 |
| Tela, Jersey | −24,4%; 28,1 | −22,7%; 28,3 |
| Jeans, Lana | −22,2%; 20,9 | −23,8%; 12,7 |
| Jeans, Seta | −26,2%; 25,8 | −20,5%; 27,6 |
| Jeans, Jersey | −31,2%; 29,8 | −28,4%; 29,0 |
| Seta, Jersey | −6,7%; 17,1 | −10,0%; 18,6 |
| Seta, Lana | +5,4%; 15,7 | −4,2%; 24,9 |
| Jersey, Lana | +13,0%; 16,1 | +6,5%; 24,8 |

Prima di T2 il capo cambiato distava dal caduto in media 5,4–15,8 mm sulla ruota e 3,4–26,1
sull'abito (al più 157,3), con aree diverse fino al 9%, e si fermava 5,3–6,9 s dopo il cambio.

Che cosa se ne ricava. Ogni tessuto ha ora un riposo solo, finché il capo non si tira. Due tessuti si dicono distinti se le loro
aree distano almeno il 5% (il passo di T4) nello stesso verso sui due capi; è un criterio sulla
forma, non una prova a occhio.

- **Seta e Lana non si distinguono**: sulla ruota la Lana è più larga del 5,4%, sull'abito più stretta
  del 4,2%.
- **Tela e Jeans** si distinguono solo per l'area (8–10%): stesse creste e pochi millimetri.
- Le altre otto coppie sono distinte; le più strette sono Jersey e Lana sull'abito (6,5%) e Seta e
  Jersey sulla ruota (6,7%).
- **L'ordine Jeans > Tela > Lana > Seta** vale sulla ruota (passi 9%, 15%, 5%) e non sull'abito:
  Jeans 1381 > Tela 1279 > **Seta 1099 > Lana 1053**.

Non provato: altre taglie e altri capi, e se a occhio le coppie distinte lo sembrano (T6).

## Misure di T3 (2026-12-27)

`cargo test -p mou-sim --release --test fabric_presets -- --ignored --nocapture measure_the_drape`

Prova di Cusick sull'oracolo CPU: disco di 300 mm tenuto fermo tra due dischi di 180 mm, luce
dall'alto; coefficiente = ombra della corona / corona piana, in %. Le due misure sono scritte a
memoria: da verificare con il testo della norma (ISO 9073-9). Passo della maglia e sotto-passi del
prodotto (15 mm, 30). Un **provino** è lo stesso disco con un'altra irregolarità di partenza (0,05 mm):
da solo si sposta fino a 2 punti, secondo quante pieghe fa, quindi il coefficiente è la media di
cinque. Nessuna tela attraversa se stessa, tutti si fermano.

| Tessuto | Provini 0–4 | Provini 5–9 | Min–max dei dieci | Pieghe | Valore pubblicato | Oggi |
|---|---|---|---|---|---|---|
| Tela | 44,9 | 45,2 | 43,7–45,7 | 6–7 | cotone 120 g/m²: 34,7 (31–39); 304 g/m²: 53,7 (50,6–56,1) [1] | tra i due |
| Jeans | 60,0 | 60,0 | 59,3–60,5 | 5–6 | senza fonte | non giudicabile |
| Seta | 21,9 | 22,3 | 21,3–22,8 | 9 | georgette 26,9; raso 31,8 [2] | **fuori: cade troppo**, 5 punti sotto il minimo |
| Jersey | 14,8 | 14,8 | 14,7–14,8 | 10 | senza fonte | non giudicabile |
| Lana | 25,8 | 25,9 | 25,4–26,6 | 6–8 | nessun numero; ordine cotone > lana > seta [3] | ordine giusto, 4 punti sopra la Seta |

Fonti, trovate dal coordinamento e non rilette da chi ha scritto la prova:
[1] JTATM vol. 10 n. 3 (2018), «New Methods of Assessment of Fabric Drape», tabella 2: **letta**.
[2] «Apparel Performance of Flame Retardant Silk Fabrics»: **solo estratto** di ricerca.
[3] Studio su quattro fibre naturali a tela, scispace 5c1ru9oqlp (cotone > lino > lana > seta):
**solo estratto**. Per denim, flanella di lana e jersey di cotone nessun numero trovato: non fissano
una soglia. Non è detto che le fonti usino gli stessi due dischi.

La Tela (150 g/m²) non è nessuno dei due cotoni: sta sopra quello da camicia, che le è più vicino di
peso. Il test accetta da 31 a 56,1, cioè solo «tra i due»; T4 non la tocca.

**Ripetibilità.** Stesso provino due volte: stessi byte. Due cinquine diverse: al più 0,4 punti (la
Seta; in proporzione l'1,8%), sotto la soglia di **un punto** del test `the_drape_repeats`.

**Passo della maglia** (media di tre provini):

| Tessuto | 15 mm, 30 sotto-passi | 10 mm, 30 | 7,5 mm, 30 | 15 mm, 120 | 10 mm, 120 | 7,5 mm, 120 |
|---|---|---|---|---|---|---|
| Tela | 45,0 | 45,0 | 34,3 | 45,6 | 50,2 | 48,7 |
| Jeans | 60,1 | 53,1 | 41,0 | 63,7 | 66,0 | 63,6 |
| Seta | 22,2 | 22,2 | 22,2 | 22,7 | 26,1 | 25,0 |
| Jersey | 14,8 | 17,2 | 14,3 | 14,9 | 17,3 | 14,5 |
| Lana | 25,4 | 27,0 | 24,3 | 26,2 | 30,2 | 30,2 |

**«Poco sensibile al passo» non è raggiunto** ai sotto-passi del prodotto: da 15 a 10 mm si va da 0
(Tela, Seta) a −7 punti (Jeans), e a 7,5 mm Tela e Jeans perdono 11 e 19 punti. Con 120 sotto-passi
il crollo sparisce e le differenze tra passi restano entro 4,6 punti: su una maglia fitta 30
sotto-passi non bastano a portare la rigidezza a flessione. A 15 mm il prodotto è vicino al suo
limite (0,1–3,6 punti sotto i 120 sotto-passi). La taratura vale quindi per 15 mm e 30 sotto-passi:
cambiando `STEP_MM` o i sotto-passi va rifatta.

**Sensibilità** (15 mm, 30 sotto-passi, media di cinque; in punti rispetto alla prima cinquina):

| Tessuto | piega ×0,5 | piega ×2 | peso ×0,5 | peso ×2 | sbieco ×0,5 | sbieco ×2 |
|---|---|---|---|---|---|---|
| Tela | −14,4 | +15,6 | +17,4 | −17,5 | −0,4 | −0,1 |
| Jeans | −16,5 | +13,9 | +17,2 | −19,9 | −1,0 | 0,0 |
| Seta | −0,9 | +7,2 | +9,1 | −2,7 | 0,0 | +2,1 |
| Jersey | −1,4 | +2,8 | +4,9 | −4,8 | +1,1 | +0,4 |
| Lana | −4,0 | +12,2 | +14,9 | −7,2 | −0,5 | +0,8 |

Contano `bend` e `density`, quasi alla pari e in versi opposti; `bias` sposta al più 2 punti. Il peso
è quello con cui il tessuto si vende, quindi la leva di T4 è `bend`. Sotto il 25% circa ammorbidire
ancora cambia poco: Seta e Jersey si muovono soprattutto irrigidendoli o alleggerendoli.

**Per T4.** Con `bend` doppio la Seta va a 29,1, dentro i valori pubblicati, ma sopra la Lana di oggi
(25,8): per tenere cotone > lana > seta va irrigidita anche la Lana (con `bend` doppio 37,9). Fatto in
T4, qui sotto; da allora il test `the_drape_is_that_of_the_literature` gira con gli altri.

Non provato: attrito e rigidezze lungo i fili; la GPU; il confronto con un tessuto vero.

## Taratura di T4 (2026-12-27, D202)

Cambiano due numeri di `fabric.rs`, tutti e due `bend` (g·mm²/s²): **Seta da 1,5e3 a 2,5e3, Lana da
1,3e4 a 2,6e4**. Jeans e Jersey erano già a posto; pesi, fili, sbieco e attrito restano quelli di
prima. Maglia del prodotto: 15 mm, 30 sotto-passi (`STEP_MM`, `DRAPE_SUBSTEPS`).

Cusick, media di cinque provini; area dell'orlo alla 44, caduto da capo, con il passo rispetto al
tessuto sopra; riposo in passi (limite 1290). In grassetto ciò che cambia.

| Tessuto | Cusick, % | gonna-ruota, cm² | abito, cm² | Riposo ruota / abito |
|---|---|---|---|---|
| Jeans | 60,0 | 1399,6 | 1381,4 | 368 / 392 |
| Tela | 44,9 | 1274,5 (−8,9%) | 1278,6 (−7,4%) | 360 / 392 |
| Lana, prima | 25,8 | 1088,6 (−14,6%) | 1052,5 (−17,7%) | 336 / 312 |
| **Lana, dopo** | **37,9** | **1192,6 (−6,4%)** | **1199,8 (−6,2%)** | 360 / 424 |
| Seta, prima | 21,9 | 1032,5 (−5,2%) | 1098,6 (**+4,4%**, ordine rovesciato) | 392 / 368 |
| **Seta, dopo** | **28,0** | **1106,1 (−7,3%)** | **1134,6 (−5,4%)** | 408 / 376 |
| Jersey, prima | 14,8 | 963,3 (−6,7%) | 988,7 (−10,0%) | 344 / 376 |
| Jersey, dopo (uguale) | 14,8 | 963,3 (−12,9%) | 988,7 (−12,9%) | 344 / 376 |

Zero incroci tela-tela in tutti i casi. I due capi e Cusick si accordano, nessun compromesso. Tra
vicini, in Cusick, 15,1, 7,0, 9,9 e 13,2 punti (almeno 5). Lo fissano
`the_drape_is_that_of_the_literature` (mou-sim) e `the_hem_tells_the_fabrics_apart` (mou-core,
`wheel_probe.rs`, GPU), che girano con gli altri test.

**Cambiando tessuto** invece di lasciar cadere (prima di T2) l'ordine vale anche lì: Lana 1186,5 e
1198,7 cm², Seta 1088,2 e 1053,8, Jersey 927,1 e 965,9. Con il criterio di T1 (aree dei due modi che
non si toccano, almeno 5%) si distinguono ora tutte le coppie; la più stretta è Seta e Lana
sull'abito, 5,3%.

**Quanto è stretta.** Poco margine per la Seta: a 2,4e3 Cusick scende a 26,3, fuori; a 2,6e3 l'area
sull'abito è 1141,0, il 4,9% sotto la Lana. Con la Lana a 2,7e4 entra anche 2,6e3. Ogni cambio di
maglia, sotto-passi o contatto può farla uscire: il test lo dice.

**Che cosa è scelta e che cosa no.** La Seta sta a metà dell'intervallo KES-F già scritto nel codice
(0,01–0,04 gf·cm²/cm; ora 0,025). La Lana no: 0,27 è un terzo sopra gli 0,08–0,2 dati lì per i
pettinati, ed è una scelta per la forma, senza fonte. **Scartato:** Lana a 220 g/m² con 2,1e4 (0,21,
quasi dentro l'intervallo): dà le stesse forme (1196,8 e 1198,7 cm², Cusick 37,6), ma cambia il peso
per ottenere ciò che dà una leva sola.

Non provato: altre taglie e altri capi per l'ordine (T5), a occhio (T6), un tessuto vero.

## Tenuta di T5 (2026-12-27), senza il benchmark

`cargo test -p mou-core --release --test fabric_hold -- --ignored --nocapture` (circa 5 minuti).
Jeans, Lana, Seta e Jersey, taglie 38, 44 e 54, caduti da capo nell'app (GPU), valori di D202.

**I 13 capi interi: 156 casi su 156** fermi entro 1290 passi, zero coppie che si incrociano, cuciture
≤1 mm. Peggiori casi per tessuto (Tela per confronto, 39 su 39):

| Tessuto | Riposo più lungo, passi | Cucitura più aperta, mm | Più vicino alla pelle, mm (solo riportato) |
|---|---|---|---|
| Jeans | 456 (`abito-lungo` 54) | 0,643 (`abito-chemisier` 38) | 0,58 (`corpetto-manica` 38) |
| Lana | 496 (`abito-lungo` 54) | 0,645 (`abito-chemisier` 38) | 0,59 (`pantaloni` 38) |
| Seta | 512 (`abito-lungo` 54) | 0,699 (`abito-chemisier` 38) | 0,78 (`abito-monospalla` 44) |
| Jersey | 472 (`abito-lungo` 54) | 0,639 (`abito-chemisier` 38) | 0,74 (`pantaloni` 44) |
| Tela | 440 | 0,681 | 0,67 |

La cucitura più aperta è sempre di `abito` e `abito-chemisier` alla 38, anche in Tela: dipende dal
capo, non dal tessuto. Quattro dei casi più stretti girano con gli altri test (`the_tightest_cases_hold`).

**I due mezzi capi, `gonna` e `corpetto`: 7 casi su 24.** Sono il solo lato sinistro, a specchio spento
(`tests/golden/README.md`): niente li regge dall'altra parte del corpo. Il test li stampa e non li
giudica; gli stessi capi interi, `gonna-piega` e `corpetto-piega`, tengono in tutti i tessuti.

- `gonna`: 0 su 12, scivola via o resta in moto incrociata. In Tela uguale (0 su 3), e uguale Seta e
  Lana con i valori di prima di D202.
- `corpetto`: 7 su 12. In Seta scivola via a ogni taglia, anche con i valori di prima di D202; alla 54
  Lana (anche prima di D202) e Jersey (mai cambiato, e anche senza contatto) non si fermano. In Tela
  si ferma a ogni taglia: qui il tessuto conta, e perché proprio questi non è stato cercato.
- D201 non c'entra: cambia solo il cambio di tessuto a capo addosso, qui si cade sempre dalla posa.

**Ordine dell'area dell'orlo** (solo riportato; passo di ognuno rispetto al tessuto sopra). Jeans > Tela
> Lana > Seta > Jersey vale su tutti e sette i capi con gonna e orlo ad anello, a 38, 44 e 54. Il
passo di almeno 5%, fissato alla 44 su ruota e abito, altrove non sempre c'è:

| Capo | Taglia | Tela | Lana | Seta | Jersey |
|---|---|---|---|---|---|
| gonna-ruota | 38 / 54 | −9,0 / −6,8% | −9,6 / −7,0 | −10,7 / −7,8 | −8,6 / −5,3 |
| abito | 38 / 54 | −11,0 / −7,2 | **−3,5 / −3,9** | −10,9 / −5,3 | −8,9 / −12,0 |
| abito-chemisier | 38 / 54 | −12,0 / −7,0 | **−3,1 / −3,7** | −10,3 / −7,2 | −9,6 / −10,3 |
| abito-monospalla | 38 / 54 | **−4,4** / −5,4 | −7,0 / **−3,7** | −8,0 / −6,9 | −13,7 / −8,4 |
| gonna-piega | 38 / 54 | −7,7 / −9,7 | **−2,3 / −4,6** | **−4,4 / −1,6** | −11,4 / −7,0 |
| gonna-guidata | 38 / 54 | −9,0 / −10,2 | **−2,0 / −4,2** | −5,5 / **−1,7** | −10,5 / −6,4 |

In grassetto sotto il 5%: Tela e Lana sono le più vicine, e sulle gonne dritte alla 54 lo sono Lana e
Seta. `corpetto-piega` ha un anello in vita, uguale in ogni tessuto (entro 0,5%). Gli altri capi non
hanno un anello solo.

Non provato: `gpu/sim_abito_fall` ≤8 ms, le altre sei taglie, il cambio di tessuto su questi capi.

## Riconoscerli senza il colore (2026-12-27, D205)

Jeans, Tela e Lana sull'abito sembravano uguali nel foglio grigio di T6.

**Che cosa limitava.** `MOU_SHEET_DUMP=<cartella> cargo test -p mou-core --release --test fabric_extremes -- --ignored --nocapture`:
abito alla 44, Tela con un numero alla volta portato all'estremo, sulla GPU.

| Caso | Area orlo, cm² | Creste |
|---|---|---|
| Tela | 1278,6 | 7 |
| piega ×0,1 / ×0,3 | 1024,5 / 1128,7 | 11 / 9 |
| piega ×3 / ×10 / ×100 | 1476,7 / 1642,7 / 1728,4 | 7 / 6 / 4 |
| peso ×3 | 1041,3 | 8 |
| sbieco ×0,1 / ×10 | 1227,2 / 1288,8 | 7 / 7 |
| attrito 0 | 1248,3 | 7 |
| 120 sotto-passi: Tela / Jeans di D202 / Lana | 1363,3 / 1495,0 / 1232,2 | 7 / 7 / 7 |
| 120 sotto-passi: piega ×10 | 1868,4 | 5 |
| maglia 10 mm, 120 sotto-passi: Tela / Lana | 1357,3 / 1272,0 | 7 / 9 |

- La rigidezza **arriva** al solutore e conta: da ×0,1 a ×100 l'abito passa da 11 creste a 4.
- Conta però piega **diviso** peso, e il taglio tiene **sette creste negli stessi posti** almeno da ×1 a ×3.
  Per la Tela il rapporto è 107, per la Lana 100, per i Jeans di D202 210: tutti e tre in quel tratto.
- I 30 sotto-passi tolgono ai tessuti rigidi una parte della larghezza (Jeans −8%, piega ×10 −12%), ma con 120 le
  creste di Tela, Jeans e Lana restano sette: non è quello il limite. Solutore non toccato.
- Sbieco e attrito quasi non si vedono.
- La Lana non ha spazio: sta tra Tela e Seta con passi appena sopra il 5%, e la Tela non si tocca.
- **Il foglio di T6 dava a tutti l'aspetto della Tela**: trama, lucido e cuciture non c'erano. Con lo stesso
  grigio ma l'aspetto di ognuno, la Lana si riconosceva già dalle strisce; Jeans e Tela no.

**Che cosa cambia.**

1. Jeans, `bend` da 8,0e4 a **1,6e5**: 1,6 gf·cm²/cm, dentro gli 0,5–2 del denim già scritti nel codice. Quale punto
   dell'intervallo è una **scelta**: un denim grezzo.
2. Jeans, aspetto (scelte a occhio): fiammature lunghe nell'ordito (3,5 × 90 mm) che restano a capo intero; `wear` da 0,22 a
   0,45, bordi e cuciture più chiari.
3. Seta, aspetto (scelte a occhio): `roughness` da 0,52 a 0,6, `gloss` da 1,0 a 0,9, `anisotropy` da 0,8 a 0,75, `mottle` da 0,05 a 0,06. A 0,68 non
   sembrava più seta.

| Tessuto | Cusick, % | gonna-ruota, cm² | abito, cm² |
|---|---|---|---|
| Jeans, prima | 60,0 | 1399,6 | 1381,4 |
| **Jeans, dopo** | **73,9** | **1496,2** | **1487,7** |
| Tela | 44,9 | 1274,5 (−14,8%) | 1278,6 (−14,1%) |
| Lana, Seta, Jersey | come D202 | come D202 | come D202 |

Per il denim nessun valore pubblicato di Cusick: 73,9 non è giudicabile. Tenuta dei Jeans: 39 capi interi su 39 (13 × 38/44/54) fermi entro
464 passi, zero incroci, cuciture al più 0,617 mm.

**A occhio** (`fabric_sheet`, ora in tre serie: `forma`, `grigio`, `colori`). In grigio, a capo intero: Lana a strisce, Jeans con
fiammature sottili e doppia impuntura chiara, Tela liscia. In piccolo Jeans e Tela restano la coppia più vicina. **Con la sola
forma** Tela e Lana sono ancora quasi uguali, e i Jeans solo un po' più larghi. La Seta ha riflessi larghi e morbidi, non più da
vinile, ma si legge come raso, mentre i suoi numeri sono di un crêpe de Chine. Lo guarda
`the_weave_tells_denim_calico_and_wool_apart_in_grey` (variazione del grigio sul corpetto: Tela 0,26, Jeans 1,83, prima 1,20, Lana 2,73).

Non provato: `gpu/sim_abito_fall` e il tempo della passata `main`; un tessuto vero.

## Tela e Lana: quale differenza vera si vede (2026-12-28)

Domanda: quale numero, spostato dentro i valori veri della lana, cambia a vista la forma a riposo di
`abito` e `gonna-ruota` alla 44?

**Misura del successo, scritta prima delle prove.** Una differenza vale se, su **tutti e due** i capi e
nello stesso verso:

1. tra Tela e Lana cambia il numero di creste dell'orlo, oppure la loro profondità media (cresta meno
   cavo che segue) di almeno il 25%, oppure l'area dell'orlo di almeno il 10%;
2. lo scarto è almeno il doppio del rumore: lo stesso tessuto con `bend` spostato del 2%;
3. l'ordine Jeans > Tela > Lana > Seta > Jersey tiene, con passi di almeno 5%;
4. si vede nella fotografia grigia, stesso aspetto per tutti, guardata da chi scrive.

Un numero alla volta, partendo dalla Lana di oggi e restando nell'intervallo pubblicato.

**Risposta: nessuno. Non cambia niente nel prodotto.**

`MOU_ONLY=wool MOU_GARMENT=abito MOU_SHEET_DUMP=<cartella> cargo test -p mou-core --release --test fabric_extremes -- --ignored --nocapture`
(per la gonna `MOU_GARMENT=ruota`). Taglia 44, GPU, caduti dalla posa. In ogni casella prima
`abito`, poi `gonna-ruota`. *Seta sotto*: quanto l'orlo della Seta sta sotto quello del caso; deve
essere almeno 5%.

| Caso | Area orlo, cm² | Rispetto alla Tela | Seta sotto | Creste | Profondità media, mm |
|---|---|---|---|---|---|
| Tela | 1282,1 / 1274,5 | | | 7 / 6 | 119 / 130 |
| **Lana di oggi** | 1203,2 / 1201,0 | −6,2 / −5,8% | 5,1 / 7,9% | 7 / 7 | 116 / 112 |
| peso 220 g/m² | 1234,1 / 1255,8 | −3,7 / −1,5 | 7,5 / 11,9 | 7 / 7 | 116 / 111 |
| peso 300 | 1171,2 / 1167,0 | −8,6 / −8,4 | **2,5** / 5,2 | 7 / 7 | 117 / 113 |
| sbieco 0,6 gf/(cm·grado) | 1199,1 / 1194,9 | −6,5 / −6,2 | **4,8** / 7,4 | 7 / 7 | 116 / 113 |
| sbieco 1,2 | 1205,1 / 1207,7 | −6,0 / −5,2 | 5,3 / 8,4 | 7 / 7 | 116 / 112 |
| fili ×0,5 (senza fonte) | 1176,5 / 1172,7 | −8,2 / −8,0 | **3,0** / 5,7 | 7 / 7 | 111 / 108 |
| fili ×2 (senza fonte) | 1234,2 / 1251,6 | −3,7 / −1,8 | 7,5 / 11,6 | 7 / 7 | 120 / 113 |
| attrito 0,2 (senza fonte) | 1186,2 / 1167,1 | −7,5 / −8,4 | **3,8** / 5,2 | 7 / 6 | 115 / 127 |
| attrito 0,8 (senza fonte) | 1212,8 / 1212,0 | −5,4 / −4,9 | 5,9 / 8,7 | 7 / 7 | 116 / 114 |
| spessore del contatto da 2 a 2,3 mm | 1207,8 / 1200,2 | −5,8 / −5,8 | 5,5 / 7,8 | 7 / 7 | 116 / 112 |
| piega 0,08 gf·cm²/cm | 1070,3 / 1052,4 | −16,5 / −17,4 | **Seta sopra** | 9 / 9 | 89 / 82 |
| piega 0,14 | 1078,1 / 1102,7 | −15,9 / −13,5 | **Seta sopra** | 7 / 9 | 116 / 89 |
| piega 0,2 | 1172,5 / 1155,3 | −8,5 / −9,4 | **2,6 / 4,3** | 9 / 7 | 89 / 115 |
| Seta | 1141,5 / 1106,1 | −11,0 / −13,2 | | 9 / 9 | 80 / 77 |

Rumore (`bend` +2%, Tela e Lana): area al più 0,4%, stesse creste, profondità al più 0,2 mm. Zero
triangoli incrociati e tutti fermi entro 496 passi. Gli intervalli di peso, sbieco e piega sono quelli
dei pettinati già scritti in `fabric.rs`, a memoria e senza un documento citato. L'attrito nel
solutore è un numero solo, per pelle e tela insieme. Lo spessore è uguale per tutti i tessuti: provato
cambiando le due costanti, poi rimesse a posto; 0,3 mm in più è una stima, senza fonte.

Che cosa se ne ricava.

- **Peso, sbieco, fili, attrito e spessore** spostano l'area di pochi punti e non toccano le creste
  dell'abito. Lo sbieco e lo spessore non fanno quasi niente.
- **Solo la piega cambia la forma**, e la Lana di oggi (0,28) è sopra i valori pubblicati, cioè più
  vicina alla Tela di una lana vera. Dentro l'intervallo però il passo con la Seta non tiene mai: a
  0,08 e 0,14 l'ordine si rovescia.
- **Sull'abito non c'è posto**: la Seta sta l'11,0% sotto la Tela e due passi da 5% ne prendono 9,75.
  Per la Lana restano 1202–1218 cm². Con quell'ordine un passo di 10% è impossibile: potevano
  servire solo le creste, e nessun caso le cambia nello stesso verso sui due capi tenendo l'ordine.
- **A occhio** (`out/lana/tela-lana-forma.png`: Tela, Lana di oggi, Lana a 0,14, Seta). Sulla ruota
  Tela e Lana di oggi si distinguono già: la Lana ha una piega in più sul davanti. Sull'abito no, e
  **nemmeno la Lana a 0,14**, che ha l'orlo più stretto del 16%: stesse pieghe negli stessi posti.
  L'area da sola quindi non basta a far riconoscere un tessuto su questo taglio.

**Attrito di piega (isteresi): non provato, solo ragionato.** Un capo che cade dalla posa si piega quasi
sempre nello stesso verso, quindi l'attrito interno agisce come una rigidezza in più: porterebbe la
Lana verso la Tela. Per allontanarle andrebbe messo alla Tela, che tiene tutti i golden, e tra ×1 e ×3
di rigidezza l'abito tiene comunque sette creste. In più serve uno stato per ogni cerniera (un buffer e
una passata per scriverlo): non è quasi gratis.

**Che cosa resta aperto, da decidere e non da tarare**: tenere l'ordine Lana > Seta o dare alla Lana
la piega pubblicata (0,14) e lasciarla cadere quanto la Seta. Sull'abito non basterebbe comunque a
riconoscerla. Finché non c'è un tessuto misurato, tra Tela e Lana lavora la trama (D205).
