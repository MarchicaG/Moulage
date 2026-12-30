# M7 — Orli allungati su pezzi che si aprono a ventaglio

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

## Causa, verificata

`drop_hem` allunga l'orlo sul pezzo chiuso e ne controlla l'incrocio; il ventaglio (`spread_to_fan`) si apre
dopo. Un telo con la vita di 100 mm e l'orlo di 90, 40 mm sotto, ha i fianchi che si incontrano 360 mm più giù:
a 800 mm era `HemCrossing`, anche se con 22,5° di ventaglio è un telo giusto con 430 mm di orlo. Lo stesso
sull'abito lungo a otto teli: rifiutato a tutte e nove le taglie (`tests/hem_fanned.rs` di `mou-core`, scritto prima
della correzione).

## Correzione (`crates/mou-pattern/src/fanned.rs`, `drop_hem_fanned`)

Se l'orlo allungato così com'è si incrocia, o scende sotto un quarto della sua lunghezza
(`HEM_NARROW_SHARE`), e il documento chiede un ventaglio, una parte dell'apertura si fa **prima** di allungare:

- i fianchi si aprono come pezzi rigidi, quindi `ventaglio = base + giro`, prima o dopo l'allungamento; il
  giro che serve in tutto è `T = ventaglio − base`;
- prima si fa solo quello che rende i fianchi paralleli all'orlo (`A`): `min(T, A)`; il resto lo fa l'apertura
  di sempre. `A` non dipende dal ventaglio, quindi trascinandolo l'orlo allungato non cambia;
- se `T ≤ A` il contorno provato è già quello che si taglia: se si incrocia, resta `HemCrossing`.

Il controllo dell'incrocio è lo stesso di prima, esatto, su ogni contorno restituito. Fuori da quel caso i byte
sono quelli di prima. Il quarto è una scelta: un orlo quasi nullo ha due o tre tagli, e tutto il ventaglio si
aprirebbe lì, con spigoli sulla vita. Vale anche per un documento già salvato con un orlo così stretto e un
ventaglio: la sua forma cambia (nessun golden è in quel caso).

Nel core l'orlo di un pezzo dipende dal ventaglio, dalle gambe delle pince a V e dai centri **solo** se è in quel
caso (`DropsMade::narrow`); per gli altri trascinare il ventaglio non rifà l'orlo. I trascinamenti di orlo e
ventaglio chiedono la stessa cosa prima di scrivere.

## Abito lungo a otto teli (180°)

`cargo run -p mou-core --release --example make_garments -- --prove DIR abito-otto-teli` (ricetta
`panelled_dress`, non è un golden). Orlo +800 mm, ventaglio 22,5° per telo.

| Taglia | Esito | Avvisi di stampa | Fogli A4 / A0 | Cucitura peggiore | Addosso |
| --- | --- | --- | --- | --- | --- |
| 38 | si cuce | nessuno | 45 / 5 | 0,007 mm | fermo, cuciture 0,45 mm, pelle 0,85 mm |
| 44 | si cuce | nessuno | 46 / 5 | 0,005 mm | fermo, 0,47 mm, 1,40 mm |
| 54 | si cuce | nessuno | 50 / 5 | 0,006 mm | fermo, 0,28 mm, 1,36 mm |

Anche le altre sei taglie. Dalla 44 in su il fianco davanti chiuso ha già più di 22,5° (fino a 33,5° alla 54): resta
chiuso, e la ruota è di 181° alla 44 e 202° alla 54 (180° fino alla 42).

## Proposta, non fatta: l'orlo di una gamba

Prova: i pantaloni della ricetta tagliati a 480 mm da terra (interno gamba dritto dalla coscia), orlo
allungato, senza ventaglio. Angolo tra i due bordi che arrivano all'orlo (negativo: si avvicinano):

| Taglia | Davanti, ultimi 30 / 200 mm | Dietro, ultimi 30 / 200 mm |
| --- | --- | --- |
| 38 | −8,7° / −9,7° | −29,4° / −30,3° |
| 44 | −16,3° / −15,0° | −34,7° / −40,1° |
| 54 | −24,7° / −23,1° | −48,3° / −55,0° |

A 100 mm l'orlo del dietro passa da 87–112 mm a 35–48; da 200 mm in poi è `HemCrossing`. Leggere la
direzione su un tratto più lungo non serve: gli angoli sono gli stessi. Con un ventaglio, anche di 1°, ora la
gamba si accetta, ma non è la cura: per arrivarci il pezzo si apre di tutto l'angolo e l'orlo del dietro
passa da 87–112 a 445–657 mm, una campana.

Serve quindi un'altra **regola di direzione**. Proposta: quando i due bordi si avvicinano e l'orlo non ha
ventaglio, tutti e due proseguono lungo la loro bisettrice, paralleli: gamba dritta, orlo lungo quanto
quello di partenza, ogni prolungamento ancora di `mm` esatti (le cuciture restano pari).

- Contro: al ginocchio il bordo fa uno spigolo pari a metà dell'angolo (4–12° davanti, 15–27° dietro), e la
  bisettrice può non essere il drittofilo.
- Da decidere: se vale sempre, cambia la forma dei documenti salvati con bordi che si avvicinano (anche una
  gonna a tubino allungata, che oggi continua a stringersi); se vale solo dove oggi si incrocia, i
  documenti non cambiano ma trascinando l'orlo la gamba si stringe e poi, di colpo, torna larga.
- Consiglio: una scelta esplicita per linea ("dritto" o "segue i fianchi"), dritto per i nuovi orli di gamba. È un
  campo nuovo nel file: decisione del coordinatore.
