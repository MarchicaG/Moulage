# Agio in vita: il capo che si regge in vita non deve scivolare

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Trovato il 2026-12-24 da `crates/mou-core/tests/band_rest.rs`: con l'agio uniforme (10 mm, cioè 63 mm di giro ovunque) i pantaloni di riferimento scendono di 50–66 mm.

**Scelta.** Nei capi che si reggono in vita l'agio in vita si ferma a 5 mm di giro (C, misurato: a 7,5 mm la 38 scivola di colpo di 32 mm) e torna pieno ai fianchi. Regola nel motore, nessun campo nuovo nel file. Dal giro vita del corpo in su (o dal bordo alto del capo, se parte più in basso) lo scostamento è `min(agio, C / 2π)`; da lì ai fianchi sale con `smoothstep`; sotto non cambia. Dipende dal corpo neutro e dal documento, mai dalla superficie con agio.

**Quando vale.** Il bordo più alto gira attorno al corpo, è più vicino alla vita che al seno e sopra non c'è altro capo. Con o senza cinturino. I capi senza spalline retti dal seno restano fuori.

**Scartato.** Solo un avviso con un tocco: il tocco non ha dove scrivere senza un cambio di formato, e il capo resterebbe sbagliato.

**Task.**
- **T1** misurare C: `pantaloni` e `gonna-guidata`, agio 10 e 20, C = 0/10/15/20, nove taglie; il più grande con discesa ≤ 15 mm prima e dopo il trascinamento. Se nessuno passa ci si ferma, soglia ferma.
- **T2** scostamento per altezza in `mou-mesh/src/body/ease.rs`: spento = stessi byte; nessuna faccia rovesciata fino a 20 mm; specchio al bit; `scene/ease_drag` ≤ 16 ms; zero allocazioni.
- **T3** riconoscere il capo da linee e pezzi del documento, mai da misure sulla superficie con agio (ciclo nel grafo); non cambia durante un gesto; taglie, schizzo e PDF concordano.
- **T4** golden, esempi, verdetti: cuciture < 1 mm, altri golden identici, pantaloni «ci si entra» alle nove taglie (cerniera più lunga se serve), «tira» ≤ 12%, 90 casi fermi.
- **T5** una frase nell'interfaccia: «In vita resta aderente, così il capo sta su».

**Decide l'utente, prima di `main`:** i file già salvati con agio e retti in vita si riaprono con la vita più stretta (stessi byte, stesso formato). Dopo la tela: se 5 mm sono comodi.

**Rischi.** «Tira» più alto tra vita e fianchi; vita arricciata (la tiene il cordone: provarla, se peggiora resta fuori); meno margine per infilarsi.

**Fatto il 2026-12-24** (D191): T1–T5 sul ramo, accensione in un commit suo.

## Due capi in un documento (misurato il 2026-12-24; corretto con la via B, D200)

Una gonna e un top che non si toccano, nello stesso documento. Il corpo con agio è uno solo: con un pezzo sopra la gonna l'agio non si tiene in vita, perché si terrebbe anche nel top.

**Quanto scende** (`crates/mou-core/tests/apart_rest.rs`, Tela, taglie 38/44/54, da fermo; tirando l'orlo cambia di 1 mm al più):

| Documento | bordo | agio 0 | 5 mm | 10 mm | 20 mm |
|---|---|---|---|---|---|
| gonna sola, regola di D191 | vita | 0 | 0 | 0 | 0 |
| top senza spalline + gonna | vita | 0 | −38/−28/−25 | −62/−56/−48 | −100/−112/−138 |
| | top | +1/+2 | +1 | +1/+2 | +1/+2 |
| corpetto con spalle + gonna 25 mm sotto la vita | vita | 0/+2 | −24/−20/−18 | −46/−45/−47 | −80/−106/−129 |
| | scollo | +1 | −8/−7/−6 | −16/−14/−13 | −30/−27/−26 |

La gonna sotto il top senza spalline scende quanto una gonna sola con l'agio intero (−62/−56/−49 a 10 mm): il top non c'entra, manca solo la tenuta. Il top senza spalline resta su (D193). Oggi si evita con agio 0 o con due documenti.

**Via A: un corpo solo, con l'agio stretto solo attorno alla vita.** Dalla vita in giù come D191; in su l'agio risale invece di restare fermo.
- *Che cosa cambia*: `WaistHold` prende un ramo verso l'alto (e per un top senza spalline il minimo con la tenuta al seno); `scene::hang` deve dividere i pezzi in due gruppi separati da una striscia senza pezzi, e non confondere un abito con la cucitura in vita.
- *Prova parziale*: con 5 mm di giro dalla vita in su in tutto il top, la gonna sotto il corpetto si muove di 5 mm al più con agio 10 e 20. La forma vera, che risale, non è misurata.
- *Difetto*: il top perde agio vicino all'orlo. Se risale in 120 mm come sotto, all'orlo di un top che arriva in vita restano circa 5 mm di giro invece di 63 (agio 10), per calcolo: un top dritto diventa sagomato senza che nessuno l'abbia chiesto, e i file già salvati cambiano.
- *Costo stimato*: come D193, circa un'ora e mezza di autore, quasi tutta di misure.

**Via B: un corpo con agio per ciascun capo.** È quella giusta: ognuno ha la sua tenuta e il top non cambia.
- *Che cosa cambia*: capo = pezzi uniti da linee in comune; due serie di posizioni sulla stessa topologia, con lo stesso campo dell'agio (`EaseField`). La superficie di lavoro oggi si legge in 13 file di `mou-core` (linee, taglio, pezzi, cartamodello, caduta, specchio, schizzo, disegno, puntatore): ognuno deve sapere di quale capo parla.
- *Da decidere prima*: su quale corpo sta una linea che non è ancora di nessun pezzo; quale corpo si disegna tra i due capi; che cosa succede quando una linea nuova unisce i due capi (la superficie salta).
- *Costo*: più tappe (piano dell'architetto, superficie per capo nei 13 file, prestazioni, revisione), tempo non stimato; a ogni passo dell'agio un'applicazione in più per capo (budget 0,5 ms l'una) e linee e pezzi come oggi. Il formato del file non cambia.

**Proposta**: B, dopo l'MVP; nel frattempo niente A, che cambia il top di nascosto.

**Fatto il 2026-12-24** (D200), via B. La tabella sopra è il «prima». Dopo, stessi casi:

| Documento | bordo | agio 5 | 10 mm | 20 mm |
|---|---|---|---|---|
| top senza spalline + gonna | vita | −0,2/−0,2/−0,1 | −0,1/−0,2/−0,1 | −0,2/−0,2/−0,2 |
| | top | +1/+1/+1 | +2/+1/+1 | +2/+1/+1 |
| corpetto con spalle + gonna 25 mm sotto la vita | vita | −0,2/+0,2/+0,5 | −0,1/+0,2/+0,4 | −0,2/+0,2/0,0 |
| | scollo | −8/−7/−6 | −15/−14/−13 | −30/−27/−26 |

Tirando l'orlo la vita cambia di 0,4 mm al più. Sono i numeri della stessa gonna da sola nel suo documento, a 0,1 mm: carta e posa di ogni capo sono quelle del capo da solo, al bit (`tests/apart_pattern.rs`). Lo scollo del corpetto scende con l'agio anche senza gonna: è del corpetto, non di questa regola.

Rispetto a quanto scritto sopra: i file che sanno del capo sono 5 (linee, cartamodello, posa, nodi disegnati, corpo), perché il capo più basso legge la superficie di lavoro, che sui suoi triangoli è la sua. Le tre cose «da decidere prima» sono in D200 (5).
