# Gobbe ai fianchi alla 54

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Data: 2026-12-28. Immagini in `out/fianchi/` (`prima/`, `dopo/` e i confronti affiancati).

## Causa

La gobba è del corpo, non del capo: si vede sul manichino nudo (`prima/corpo.png`).

- Fino alla 48 il corpo cresce quasi tutto con il peso generale (`Weight`), che ingrossa insieme
  fianchi e cosce. Alla 50 questo peso arriva al suo limite (2).
- Dalla 50 in su la misura dei fianchi si raggiunge solo con il morph locale `HipsCirc`: una fascia
  alta circa 300 mm. Il peso di `HipsCirc` è 0,11 alla 48, 0,24 alla 50, 0,46 alla 52, 0,68 alla 54.
- La coscia resta ferma (615, 630, 633, 636 mm dalla 48 alla 54) e sopra i fianchi resta una conca.
- Il tessuto segue il corpo: alla 54 sta al più 1,6 mm fuori dalla superficie di lavoro. Agio e
  cartamodello non c'entrano.

## Misure sul corpo nudo

"Angolo": quanto gira il profilo visto di fronte ai fianchi, tra due corde di 100 mm.
"Conca": quanto è profondo il vuoto sotto un righello dalla vita al punto più largo.

| Taglia | Angolo prima / dopo | Conca prima / dopo (mm) | Coscia prima / dopo (mm) |
| --- | --- | --- | --- |
| 38 | 9,6° | 7,5 | 450 |
| 40 | 9,8° | 4,1 | 481 |
| 42 | 12,5° | 4,5 | 516 |
| 44 | 14,8° | 6,6 | 544 |
| 46 | 17,1° | 8,7 | 573 |
| 48 | 20,2° | 12,0 | 615 |
| 50 | 22,7° / 20,3° | 13,3 / 11,4 | 630 / 633 |
| 52 | 25,8° / 19,0° | 13,9 / 9,4 | 633 / 642 |
| 54 | 28,7° / 17,4° | 14,3 / 8,1 | 636 / 652 |

Dalla 38 alla 48 il corpo è identico al bit.

## Correzione

`crates/mou-mesh/src/body/flank.rs`: quando `HipsCirc` supera 0,125 il fianco si riempie sopra e
sotto la linea dei fianchi, in proporzione all'eccesso. Lo spostamento è solo laterale, al più
2,6 / 7,4 / 12,2 mm alla 50 / 52 / 54. Non tocca le linee di vita e fianchi, l'interno coscia, il
cavallo e le braccia: le otto misure restano identiche al bit e il fitting non cambia.

Vale anche per un corpo su misura con fianchi larghi rispetto al resto, non solo per le taglie.

## Effetto sui cartamodelli

Scarto massimo del contorno, pezzo su pezzo dopo averli sovrapposti, in mm. Dalla 48 in giù zero.

| Capo | 50 | 52 | 54 |
| --- | --- | --- | --- |
| gonna | 2,6 | 7,6 | 13,0 |
| gonna-guidata | 2,5 | 6,8 | 10,9 |
| gonna-piega | 1,9 | 5,5 | 9,5 |
| pantaloni | 0,8 | 2,5 | 4,2 |
| tuta | 0,8 | 2,4 | 4,1 |
| gonna-ruota | 0,1 | 0,3 | 0,7 |
| abiti (quattro) | 0,1 | 0,3 | 0,5 |
| corpetti e camicetta | 0 | 0 | 0 |

Nelle gonne dritte cambia soprattutto l'orlo, perché il fianco prosegue la direzione che ha ai
fianchi: alla 54 il giro dell'orlo della gonna passa da 1793 a 1743 mm (con meno svasatura).

## Limiti

- Resta una piega sotto la vita (il morph `Weight` a 2): è vicina alla misura della vita e non
  l'ho toccata.
- Il profilo di lato (pancia e sedere) non cambia.
