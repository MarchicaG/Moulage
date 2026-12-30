# Note di lavoro — Come cade la gonna a ruota (2026-12-24)

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Richiesta: dall'alto la gonna a ruota fa due anse strette ai fianchi, lungo le cuciture, e poche
onde sul resto; una ruota vera ha onde quasi uguali tutto intorno. Trovare la causa misurando, fra
cartamodello, posa di partenza, freno del riposo o contatto, e mesh; correggere solo la causa
provata, senza toccare il cartamodello e senza ammorbidire soglie o test.

**Esito in breve.** Nessuna delle quattro cause. La leva è una sola: **la rigidezza a flessione
della tela**. Raddoppiata (lunghezza di flessione da 18 a 22 mm) le creste passano da 9 a 6, tonde
e senza ricciolo. **Accesa il 2026-12-24 (D182)**: com'è andata è nell'ultima sezione; le sezioni
prima sono lo stato di quando era una proposta.

Strumento: `crates/mou-core/tests/wheel_probe.rs` (due test ignorati). Tutte le misure sono della
`gonna-ruota` golden, taglia 44, tela, parametri del prodotto, salvo dove è detto. "Cresta" =
massimo locale del raggio dell'orlo visto dall'alto, alto almeno 12 mm; le posizioni sono in
centesimi del giro (cuciture dei fianchi a 23 e 74, cerniera a 49).

## Che cosa si è misurato

Com'è oggi: l'orlo (anello di 2387 mm) fa **9 creste**, a 54, 62, 76, 88, 99, 10, 22, 35, 42, con
raggi 213, 214, 267, 267, 155, 269, 267, 206, 220 mm. Le due ai fianchi sono ricci stretti che si
richiudono su sé stessi.

### (a) Il cartamodello: escluso

- Ogni pezzo è un settore di **45,0°**. Dietro: vita a 226–233 mm dal vertice, orlo a 766–772 mm
  (un anello entro 7 mm). Davanti: vita 245→193 mm, orlo 791→733 mm.
- L'orlo è lungo 75,4–75,5 mm per ogni ottavo dell'angolo: l'ampiezza è distribuita in modo uguale,
  non sta ai fianchi.
- Centro davanti e centro dietro in drittofilo (0,0°), cuciture dei fianchi in pieno sbieco (45,0°),
  lunghe 540 mm.
- **Prova decisiva:** gli stessi pezzi resi settori esatti di anello attorno alla stessa vita (la
  carta spostata fino a 36 mm sul davanti, 5 mm sul dietro), stessa posa, stessi parametri: 8
  creste (55, 65, 74, 92, 6, 23, 33, 42; raggi 206–278 mm), due lobi larghi ai fianchi e un'ansa
  chiusa sul dietro. Non cade meglio: `out/prove/M8/ruota/ruota-tela-pianta-vera-e-anello.png`.
  Con la tela due volte più rigida l'anello fa 7 creste e la gonna vera 6.

Il cartamodello è già quasi la ruota ideale e non va cambiato per questo.

### (b) La posa di partenza: esclusa

La gonna nasce stretta (anello di 1086 mm) e cresce a 2387 mm in 92 passi. Posa alternativa di
prova, a cono (le righe dell'orlo inclinate in fuori, seno 0,5; anello di 2328 mm già alla nascita,
senza crescita): a riposo 10 creste e gli stessi ricci ai fianchi. Partire aperti non cambia dove
la stoffa finisce.

### (c) Freno del riposo e contatto: esclusi

L'elenco delle creste è identico dal passo 92 al riposo (passo 416). La forma è presa appena finita
la crescita e non cambia più: è un equilibrio, non un arresto a metà strada. La posa a cono arriva
alla stessa forma per un'altra via.

### (d) La mesh: esclusa

Passo della maglia 20 mm: 7 creste; 15 (prodotto): 9; 10: 11; 7,5: 10. Il ricciolo ai fianchi c'è a
ogni passo. Una maglia più fine fa più creste, non meno.

### Le cuciture (D175): non sono loro

Con la posa a cono, senza irrigidimento e senza cardini attraverso le cuciture: 10 creste, con
lobi a pinna ai fianchi (298 e 301 mm). Con i cardini e fattore 1: 8 creste e di nuovo i ricci.

## La leva provata: la flessione

| Flessione di tutti i cardini | Creste (taglia 44) |
|---|---|
| ×1 (oggi, 8,0e3) | 9 |
| ×1,5 | 7 |
| ×2 | 6: 57, 73, 88, 9, 25, 41; raggi 246, 326, 280, 282, 327, 246 mm |
| ×3, ×4, ×16 | 6, stella regolare a sei punte |

- Altri tessuti, oggi: Jeans (flessione dieci volte la tela) 6 creste, Seta 9.
- Altre taglie con ×2: 38 → 6, 48 → 6, 54 → 8 (oggi: 38 → 7, 54 → 8).
- Le due creste ai fianchi restano le più grandi anche a ×2 (326 mm contro 246–282). Le fa anche
  l'anello ideale, quindi vengono dal corpo (vita ovale, fianchi) e non dal taglio.
- Flessione proporzionale all'angolo invece che al seno (guadagno θ/sin θ in `bend.wgsl`): nessun
  cambiamento, 9 creste. Non è la forma della legge.
- Sottopassi della caduta (30 nel prodotto): 15 → 11 creste, 30 → 9, 60 → 9, 120 → 8. La passata di
  flessione non è del tutto arrivata a 30 sottopassi, ma anche a 120 le anse ai fianchi restano
  (diventano pinne dritte). Non basta.

### Quanto rende davvero la flessione (solutore CPU, la cui passata di flessione è quella della GPU)

Striscia tenuta orizzontale per un capo, 30 sottopassi: quanto scende la punta, mm, a 20, 30, 40 e
50 mm di sbalzo. "Teoria" è l'elastica pesante (lunghezza di flessione `c = (B/w)^⅓`).

| | 20 | 30 | 40 | 50 |
|---|---|---|---|---|
| Teoria, 8,0e3 (c = 17,6 mm) | 3,6 | 14,8 | 29,5 | 42,3 |
| Solutore, 8,0e3, maglia 10 mm | 8,1 | 22,3 | 35,9 | 47,4 |
| Solutore, 1,6e4, maglia 10 mm | 4,5 | 15,7 | 30,5 | 43,9 |
| Solutore, 8,0e3, maglia 5 mm | 9,8 | 24,1 | 35,8 | 46,6 |
| Solutore, 1,6e4, maglia 5 mm | 7,9 | 22,3 | 34,5 | 45,5 |

Con la maglia a 10 mm la tela di oggi pende come un tessuto di circa metà rigidezza (quasi come la
seta in teoria: 7,0 / 21,4 / 34,3 / 45,3), e con 1,6e4 pende come la tela vera da 18 mm. Una parte è
il cardine all'incastro, già noto (`a_clamped_strip_sags_as_a_beam`: 1,44 volte la trave a cinque
quadri), che in mezzo a un capo non c'è; quindi questa tabella dice che il numero di oggi è basso,
non di quanto. A maglia 5 mm il numero quasi non conta più (9,8 → 7,9 → 7,5 a 20 mm per 8,0e3,
1,6e4, 2,0e4): a 30 sottopassi la passata non arriva.

## La proposta

`Fabric::TELA.bend` da 8,0e3 a **1,6e4** (lunghezza di flessione da 17,6 a 22,2 mm, dentro
l'intervallo di una tela di cotone). È un numero in `crates/mou-sim/src/cpu.rs`, più i commenti di
`fabric.rs` che dicono gli altri tessuti in rapporto alla tela.

Con la modifica applicata:

- 90 casi di `drape_golden`: 90 fermi, 0 coppie incrociate (il più lento `abito-lungo 50`, 472
  passi; mediana 320).
- Trascinamenti di `gpu_touch_abito`: 9 su 9 fermi e senza coppie (riposo dopo 226–412 passi).
- Caduta dell'abito: 95° percentile 7,17 / 7,79 / 7,34 ms con la macchina carica (carico 9–12),
  riposo a 3,9 s simulati. Sotto 8 ms ma con poco margine: da rimisurare a macchina ferma.
- `app_cloth`, `app_grab`, `drape_fall`, `drape_golden`, `drape_worn_edit`, `fabric_fall`,
  `fabric_garments`, `fabric_pixels`, `hem_level`, `zip_pixels`: verdi.
- A occhio: il corpetto dell'abito è uguale, la gonna si apre di più
  (`out/prove/M8/ruota/abito-tela-dietro-18-e-22mm.png`); la ruota da dietro è una ruota
  (`ruota-tela-dietro-18-e-22mm.png`, `ruota-tela-pianta-18-e-22mm.png`).

Che cosa cade, e perché non è acceso:

| Test | Oggi chiede | Con 1,6e4 |
|---|---|---|
| `cpu_bands without_loops_the_solver_is_the_one_of_before` | impronta fissata | diversa (per forza) |
| `cpu_passes a_cord_shortens_a_free_edge` | lato lontano entro 2,0 mm da 120 | 122,22 mm |
| `cpu_touch a_strip_folded_in_a_u_lies_on_itself` | distanza minima ≥ 1,8 mm | 1,779 mm |
| `cpu_touch with_the_reaction_the_book_comes_to_rest` | sotto 5 mm/s a 5 s | 7,87 mm/s |
| `cloth_pixels gonna_ruota` | nessun pixel del corpo | 1 su 9174, da dietro, sull'orlo |

Via di mezzo provata, **1,2e4** (20 mm): cade solo l'impronta, `cloth_pixels` verde; ma la ruota fa
7 creste alla 44 (38 → 6, 48 → 8, 54 → 8) e i ricci ai fianchi restano. Non basta. A 1,4e4 cadono
già il cordino (122,10 mm) e la striscia a U (1,758 mm).

Per accenderla servono decisioni che non spettano a chi misura:

1. se i tre test del solutore devono seguire la tela del prodotto o tenere fissa la tela con cui
   sono stati tarati (misurano il solutore, non il tessuto);
2. il pixel di `cloth_pixels` va capito, non tollerato;
3. gli altri tessuti sono scritti in rapporto alla tela (commenti di `fabric.rs`): restano come
   sono, ma i rapporti cambiano (jeans 5 volte invece di 10);
4. i capi in tela già tracciati cadono più aperti: è il risultato voluto, ma si vede.

## Non fatto

- Nessuna prova con le maniche o con capi stretti oltre ad abito e pantaloni (misure: 0 coppie,
  fermi a 352 e 304 passi).
- La rigidezza resa dalla passata in mezzo a un capo (senza incastro) non è misurata.
- Più sottopassi o due passate di flessione non sono stati provati come cura: costano tempo di
  passo e a 120 sottopassi le anse restano.

## Accesa (2026-12-24, D182)

`Fabric::TELA.bend` = 1,6e4. Nessuna soglia e nessun numero dei test è cambiato. La patch pronta in
`out/prove/M8/ruota/` portava 1,2e4, la via di mezzo scartata: non è stata usata.

**Il libro che non si ferma è della prova.** Il test usa il contatto V2 (senza spigolo contro
spigolo, lista ogni 30 sottopassi), che il prodotto non usa. Velocità più alta a 5 s, mm/s
(`touch_book_probe`, ora con le leve `gpu`, `bend<n>`, `sub<n>`):

| Flessione | 0,8e4 | 1,4e4 | 1,5e4 | 1,6e4 | 1,7e4 | 1,8e4 | 2,0e4 |
|---|---|---|---|---|---|---|---|
| V2, com'è nel test | 1,11 | 3,39 | 7,74 | 7,87 | 8,34 | 12,51 | 8,06 |
| Contatto del prodotto | 0,88 | 4,17 | 2,49 | **1,23** | 0,67 | 0,31 | 0,85 |

Con il contatto del prodotto, a 1,6e4, dopo 12 s è a 0,0. La striscia a U: distanza minima 1,926 mm,
0,18 mm/s, capo a 1,989 mm dalla metà di sotto.

**Il pixel di `cloth_pixels` è corpo legittimo.** Il raggio del centro del pixel (164, 255) incontra
la punta dell'orlo a 3121,8 mm e la gamba a 3233,2, cioè 111 mm dietro; nessun vertice del capo è a
meno di 1,46 mm fuori dalla pelle. I quattro campioni del multisampling cadono tutti accanto al
tessuto. Ora un difetto deve vedersi anche da un campione. Prova che la regola non è cieca: con il
tessuto del test abbassato di 20 mm trova da 62 a 142 pixel per vista e non ne scarta nessuno; sui
casi veri ne scarta uno, quello.

**Un test in più cadeva**: `app_cloth_no_alloc` conta le allocazioni "mentre cade" dal frame 60 al
360, e l'abito ora si ferma a 352 (prima 376). Si scalda per 30 frame invece di 60; frame contati e
soglie uguali.

| Controllo | Esito |
|---|---|
| 90 casi (`the_rest_without`) | 90 fermi, 0 coppie; il più lento 472 passi (`abito-lungo` 50) |
| Trascinamenti dell'abito | 9 su 9 |
| `app_grab` | 10 su 10 |
| `gpu/sim_abito_fall`, 95°, load 10 | 6,93 · 6,85 · 6,82 ms (budget 8) |
| Riposo dell'abito | 3,8 s simulati |

**A occhio** (`out/prove/M8/tela/<capo>-prima-e-dopo.png`, taglia 44): `gonna-ruota` molto meglio,
`gonna-piega` meglio (il davanti è un arco, senza i due spigoli), `abito` un po' meglio (le due onde
dietro sono tonde; ai fianchi l'orlo fa ancora un'ansa stretta), `pantaloni` un po' più lisci,
`corpetto-manica-lunga` uguale. Nessuno peggiora.

**Che cosa resta: l'orlo tirato in su.** `the_hem_pulled_up_from_every_side` (ignorato, 12 lati)
cade con la tela nuova e cadeva già con la vecchia. Da 36 lati, 72 prese per capo:

| | abito 44 | `gonna-ruota` 38 |
|---|---|---|
| 8,0e3 | 72 ferme, 72 pulite | 71 ferme, 69 pulite |
| 1,6e4 | 70 ferme, 71 pulite | 72 ferme, 72 pulite |
| 1,4e4 | 72 e 72 | 72 e 72 |

Le due dell'abito si fermano a 1083 e 1533 passi: fino ad allora si muovono 1–3 vertici, sempre
nello stesso punto della cucitura del fianco sinistro (x −204, y 780, z −15), a 10–25 mm/s, cioè
meno di mezzo millimetro a passo. Con 1,2e4 cadono altre prese, con 1,8e4 e 2,0e4 (12 lati) nessuna:
non cresce con la rigidezza. **Causa trovata e corretta (D184):** è nel contatto, non nella tela;
con la correzione le prese ferme e pulite sono 72 su 72 per tutti e due i capi. Il conto è in
`autocollisione-note.md`, "Il tremolio dopo l'orlo tirato in su".

**Non provato:** Chrome (gli e2e); le prese in altri capi e taglie.

## L'ansa al fianco dell'abito (2026-12-24): è la diagonale della maglia; due correzioni provate, nessuna accesa

Richiesta: l'abito fermo fa un cappio stretto all'orlo, ai fianchi; trovare la causa cambiando una
cosa alla volta, correggere solo la causa provata. **Trovata al secondo giro (sotto): le diagonali
della maglia vanno tutte dallo stesso verso (`DRAPE_DIAGONALS`), e al fianco, che è in pieno
sbieco, il davanti le ha di traverso alla cucitura e il dietro lungo.** Non è corretta: cambia la
maglia di ogni capo e va provata con tutti i controlli. Strumento:
`crates/mou-core/tests/hem_probe.rs` (ignorato, stampa e basta). `abito` golden, Tela, parametri
del prodotto, senza spacco (con lo spacco sul fianco il cappio è lo stesso).

**Che cos'è.** Dall'alto l'orlo (2408 mm alla 44) non gira sempre nello stesso verso attorno al
corpo: a ogni fianco il telo dietro torna in avanti sotto il davanti per 119–148 mm, poi si
rigira con 34–38° per vertice (raggio circa 20 mm). La cucitura è in punta all'ansa. Numero usato:
millimetri di orlo che vanno all'indietro attorno all'asse del corpo, tratto più lungo (`FOLDED`).

| Taglia | 38 | 40 | 42 | 44 | 46 | 48 | 50 | 52 | 54 |
|---|---|---|---|---|---|---|---|---|---|
| Tratto ripiegato a ogni fianco, mm | 148 | 146 | 119 | 147 | 147 | 147 | 134 | 119 | 132 |

**Escluso, una cosa alla volta** (38, 44, 50 dove non è detto):

1. **Il contatto tela–tela** (`set_drape_touch(false)`, nove taglie): 148, 130, 119, 147, 161,
   147, 134, 119, 132 mm. Uguale, con in più gli incroci (fino a 276 coppie).
2. **La rigidezza di D175** (`DRAPE_STIFF` spento): 90, 118, 120 mm. Cambia la forma, non la
   quantità: senza cardini l'ansa è una pinna piatta dritta in fuori (alla 44 la cucitura è a
   z = +7), con i cardini la pinna non può stare piatta, si apre e si corica all'indietro (z = −109).
3. **La crescita** (`DRAPE_GROW_S` da 1,5 a 6 s): 147, 147, 134 mm, negli stessi punti al
   millimetro. L'ansa nasce fra il frame 10 e il 20 della crescita (orlo da 1794 a 2303 mm) e
   dal 45 non cambia più: è un equilibrio, non inerzia della posa che si apre.

Anche: **il tessuto** quasi non conta (Seta 149, 133, 135; Jeans 104, 118, 120), come per la ruota
prima di D182. **Il cartamodello non ha stoffa in più al fianco:** i due lati della cucitura sono
rette (539 mm, freccia 0 mm), a 45° dal drittofilo, e i due orli sono lunghi uguale (1186 e
1193 mm). **Addosso la cucitura gira all'indietro:** nasce verticale (z = +57 dalla vita
all'orlo) e a riposo va da (138, 1006, +56) a (240, 500, −109), dritta e tesa, 166 mm più indietro
all'orlo.

### Secondo giro: cerniera, sbieco, peso, diagonali

4. **La cerniera ×30 al centro dietro** (il suo fattore a zero in `stiffness`; 38, 44, 50): 148,
   147, 134 mm, e la cucitura all'orlo resta a z = −120, −109, −96. Non è lei.
5. **Lo sbieco non cede in modo diverso fra davanti e dietro.** Allungamento medio della stoffa
   entro 40 mm dalla cucitura, dal gradiente di ogni triangolo (38, 44, 50): lungo la cucitura
   davanti 1,0058 / 1,0084 / 1,0064, dietro 1,0089 / 1,0083 / 1,0090; di traverso davanti 0,9997 /
   0,9988 / 0,9994, dietro 0,9968 / 0,9941 / 0,9965. Meno dell'1% dappertutto e al più 0,3% di
   differenza: 1,7 mm su 539.
6. **Il peso è uguale.** Area della gonna davanti e dietro: 3959 e 4030 cm² alla 38, 4287 e 4321
   alla 44, 4652 e 4710 alla 50 (il dietro pesa da 0,8 a 1,8% in più). La gravità con due pesi
   diversi non c'è; e la prova 7, a pesi uguali, tiene la cucitura al fianco. **L'ansa non è vera.**
7. **Le diagonali della maglia: sono loro.** Con `Diagonals::Same` (D77) al fianco sinistro il
   davanti ha le diagonali di traverso alla cucitura e il dietro lungo (lati obliqui entro 40 mm,
   taglia 38: 215 di traverso e 89 lungo davanti, 90 e 212 dietro). I due versi dello sbieco non
   sono uguali, lo dice già il commento di `Diagonals::Same`. Lettura, non misurata: la cucitura ha
   da un lato una stoffa che si piega volentieri lungo di lei e dall'altro no, e si corica. Con `Diagonals::Alternate`,
   una sola modifica, nove taglie, tutte ferme e senza incroci:

| Taglia | 38 | 40 | 42 | 44 | 46 | 48 | 50 | 52 | 54 |
|---|---|---|---|---|---|---|---|---|---|
| Tratto ripiegato al fianco, oggi, mm | 148 | 146 | 119 | 147 | 147 | 147 | 134 | 119 | 132 |
| Con le diagonali alternate, mm | 119 | 103 | 90 | 89 | 74 | 104 | 90 | 90 | 89 |
| Cucitura all'orlo, z oggi, mm | −119 | −97 | −57 | −109 | −101 | −87 | −96 | −93 | −102 |
| Con le diagonali alternate, mm | −72 | −39 | −13 | −15 | −9 | −12 | −6 | −20 | −53 |
| Forcina più stretta dell'orlo (due punti a 40–160 mm lungo di lui), oggi, mm | 47,5 | 46,6 | 45,3 | 51,1 | 50,6 | 58,5 | 47,6 | 50,5 | 51,3 |
| Con le diagonali alternate, mm | 61,2 | 64,6 | 65,1 | 69,2 | 70,6 | 71,1 | 62,6 | 64,8 | 46,4 |

   Dall'alto, alla 44, il fianco è un godet aperto che punta in fuori (cucitura a x = 295, z = −15;
   nasce a z = +57), senza ricciolo: il tratto che resta (74–119 mm) è il fianco del godet, non un
   telo sotto l'altro. Alla 38 e alla 54 la cucitura gira ancora un po' (−72, −53).

**Perché non è acceso.** `Diagonals::Alternate` cambia la maglia di ogni capo: metà dei nodi con
otto vicini e metà con quattro, quindi altri colori per il solutore (D77 li aveva scelti uguali
per averne meno) e un altro costo, con `gpu/sim_abito_fall` a 7,0 ms su 8. Qui è provato solo
l'abito in Tela, nove taglie, ferme e senza incroci. Da fare prima di accenderlo: i 90 casi, i
nove trascinamenti, le prese dell'orlo, la caduta al 95°, i golden e le immagini; e guardare la
ruota, che ha le stesse cuciture in sbieco. Via più stretta da provare se il costo non regge:
tenere le diagonali uguali ma dal verso opposto nel pezzo dietro, così che i due lati di una
cucitura la vedano allo stesso modo.

### Terzo giro: due correzioni a confronto (prova, non nel codice)

- **Alternate**: `Diagonals::Alternate` per tutti i pezzi.
- **A coppie**: le diagonali restano tutte uguali dentro un pezzo, ma un pezzo le ha dal verso
  opposto del vicino quando serve (`Diagonals::Other`, la maglia di `Same` allo specchio), così i
  due lati di ogni cucitura in sbieco la vedono allo stesso modo. Regola: per ogni cucitura fra due
  pezzi, il verso dello sbieco di ciascun lato nella sua carta (segno di `dx·dy` della corda);
  stesso segno, stessa diagonale; segni opposti, diagonali opposte; si parte dalle cuciture più
  lunghe e più in sbieco e si colora il grafo dei pezzi. La metà specchiata di un pezzo ha già la
  maglia specchiata, quindi destra e sinistra vengono uguali da sole. Sull'abito: davanti e dietro
  della gonna hanno tutti e due le diagonali lungo la cucitura (taglia 44: 248 e 216 lati lungo,
  77 e 92 di traverso).

`abito`, Tela, senza spacco; tutte ferme e senza incroci nei tre casi:

| Taglia | 38 | 40 | 42 | 44 | 46 | 48 | 50 | 52 | 54 |
|---|---|---|---|---|---|---|---|---|---|
| Tratto ripiegato, oggi, mm | 148 | 146 | 119 | 147 | 147 | 147 | 134 | 119 | 132 |
| Alternate | 119 | 103 | 90 | 89 | 74 | 104 | 90 | 90 | 89 |
| A coppie | 119 | 132 | 90 | 119 | 103 | 104 | 89 | 104 | 103 |
| Cucitura all'orlo, z oggi, mm | −119 | −97 | −57 | −109 | −101 | −87 | −96 | −93 | −102 |
| Alternate | −72 | −39 | −13 | −15 | −9 | −12 | −6 | −20 | −53 |
| A coppie | −75 | −57 | −27 | −29 | −15 | −11 | −18 | −43 | −48 |
| Forcina più stretta, oggi, mm | 47,5 | 46,6 | 45,3 | 51,1 | 50,6 | 58,5 | 47,6 | 50,5 | 51,3 |
| Alternate | 61,2 | 64,6 | 65,1 | 69,2 | 70,6 | 71,1 | 62,6 | 64,8 | 46,4 |
| A coppie | 58,5 | 57,1 | 62,6 | 61,6 | 60,3 | 56,1 | 51,6 | 55,5 | 48,3 |

`gonna-ruota`, Tela (tratto ripiegato al fianco, forcina più stretta), 38 / 44 / 54: oggi 103, 105,
90 mm e 54,0 / 53,2 / 52,4; Alternate 74, 75, 74 e 63,2 / 60,2 / 46,9; a coppie 74, 75, 103 e
53,0 / 52,3 / 41,1. Alla 54 nessuna delle due migliora la forcina, e a coppie il fianco peggiora.

**Costo.** Abito 44: 5401 vertici, 9958 triangoli, 14815 cardini in tutti e tre i casi; colori dei
triangoli 10 oggi, **12 con Alternate**, 10 a coppie. Alternate aggiunge due passate su dieci a
ogni giro dei triangoli; a coppie il costo del passo è quello di oggi. Tempi non misurati.

**Gli altri capi a coppie** (38, 44, 54, Tela, una caduta ciascuno): `abito-lungo`,
`abito-monospalla`, `corpetto`, `corpetto-manica`, `corpetto-manica-lunga`, `corpetto-piega`,
`gonna-guidata`, `gonna-piega`, `gonna-ruota`, `pantaloni`, `tuta` fermi e senza incroci, a riposo
in 120–480 passi (oggi 120–448). Il golden `gonna` in questa sonda incrocia già oggi (144–637
coppie) e a coppie uguale (85–640): non è di questa modifica e non l'ho guardato.

**Raccomandata allora: a coppie (non ha retto, vedi il quarto giro).** Toglie il cappio (la cucitura torna al fianco) senza costo in più, con
`gpu/sim_abito_fall` a 7,0 ms su 8. Alternate apre un po' di più (in media 94 mm contro 107, oggi
138) ma costa due colori. Limiti da dire: la regola non può accontentare un grafo di pezzi con un
giro dispari di cuciture in sbieco, né un telo con i due lati in sbieco verso lo stesso vicino;
lì resta com'è oggi. Prima di accenderla: i 90 casi, i trascinamenti, le prese dell'orlo, i
golden, `gpu/sim_abito_fall`, le immagini, e un test che è rosso senza. Per il test una soglia
sola non basta: all'orlo la cucitura oggi sta fra z = −57 e −119 e a coppie fra −11 e −75, e i due
intervalli si toccano (la 42 di oggi, la 38 a coppie); taglia per taglia invece migliora sempre,
di 30–86 mm. Va scritto come confronto per taglia o su taglie scelte (44, 46, 48). La prova è
`MOU_DIAG=pair|alternate` in una patch fuori dall'albero, non nel codice.

### Quarto giro: la versione di prodotto di «a coppie», e perché resta spenta

Scritta e provata, poi tolta dall'albero: `scene/bias.rs` (la regola, con buffer riusati e ordine
che non dipende da come arrivano le cuciture), `Diagonals::Other` in `mou-sim`, `DRAPE_BIAS` in
`drape.rs`, `tests/bias_props.rs` (otto prove, cinque di proprietà) e `tests/side_seam.rs` (la
cucitura del fianco dell'abito a 44, 46 e 48 va all'indietro meno di 110 mm fra vita e orlo: 86,
73, 71 mm con la regola, 165 alla 44 senza). **Non è accesa e non è nel codice**: due controlli
non passano.

**La regola ha due stati, e nessuno dei due regge sulla ruota.** Messe d'accordo le due facce di
una cucitura, resta da scegliere se le diagonali le corrono *lungo* o *di traverso*. Forcina più
stretta dell'orlo, mm, nove taglie (`hem_probe`, Tela):

| Taglia | 38 | 40 | 42 | 44 | 46 | 48 | 50 | 52 | 54 |
|---|---|---|---|---|---|---|---|---|---|
| `gonna-ruota` oggi | 54,0 | 45,8 | 56,6 | 53,2 | 53,2 | 56,1 | 60,5 | 50,0 | 52,4 |
| a coppie, lungo | 27,6 | 31,1 | 50,9 | 29,0 | 68,5 | 30,1 | 67,7 | 45,3 | 68,3 |
| a coppie, di traverso | 53,0 | 60,8 | 57,6 | 52,3 | 45,3 | 38,3 | 34,9 | 46,7 | 41,1 |
| Alternate | 63,2 | 49,0 | 65,9 | 60,2 | 58,4 | 56,2 | 51,8 | 58,0 | 46,9 |
| `abito` oggi | 47,5 | 46,6 | 45,3 | 51,1 | 50,6 | 58,5 | 47,6 | 50,5 | 51,3 |
| a coppie, lungo | 58,5 | 57,1 | 62,6 | 61,6 | 60,3 | 56,1 | 51,6 | 55,5 | 48,3 |
| a coppie, di traverso | 46,5 | 39,6 | 25,8 | 52,4 | 35,7 | 66,4 | 36,4 | 79,0 | 84,6 |
| Alternate | 61,2 | 64,6 | 65,1 | 69,2 | 70,6 | 71,1 | 62,6 | 64,8 | 46,4 |

- *Lungo* è lo stato misurato nel terzo giro sull'abito, e lì va bene a tutte le taglie. Sulla
  ruota fa forcine di 27–31 mm a quattro taglie su nove: alla 38 e alla 40 al centro dietro (x ≈
  10–15, z ≈ −93…−112), alla 44 e alla 48 al fianco (x ≈ ±290–300), con 120 e 118 mm ripiegati
  contro 105 e 89 di oggi.
- *Di traverso* sulla ruota peggiora dalla 46 in su, e sull'abito è erratico: la cucitura del
  fianco va da z = −42 a +64 secondo la taglia e alla 42 la forcina è di 25,8 mm.
- La misura del terzo giro sulla ruota (38, 44, 54) era dello stato *di traverso*, non di quello
  dell'abito: la prova sceglieva il primo pezzo per ordine delle cuciture. Per questo sembrava
  reggere.
- Specchiare la maglia di un pezzo cambia anche come le diagonali arrivano ai suoi centri (in
  piega o cuciti), che sono in drittofilo e che la regola non guarda: è lì che la ruota 38 e 40 si
  chiude. Lettura, non misurata.

**I 90 casi.** `drape_golden` (33 prove): con *a coppie, lungo* 32 passano e
`bodice_rests_at_46` cade (`corpetto-piega` 46 non arriva a riposo, lasciato al limite dei passi a
99 mm/s); con **Alternate cade la stessa** (84 mm/s). Oggi passa, due volte su due. Non provati
con nessuna delle due: i nove trascinamenti, le prese dell'orlo, i golden.

**Costo, misurato** (`headless --until-still`, abito 44, 95° percentile di `sim.solve`, macchina
carica, carico 10–17: rumoroso): oggi 6,85 / 6,83 / 6,89 ms; a coppie 6,94 / 6,96 e una volta
9,23 sotto carico 17; Alternate 7,21 / 7,10 / 7,08. Budget 8. Alternate costa circa 0,3 ms.

**Dove siamo.**

- La causa è provata e non cambia: con le diagonali tutte dallo stesso verso i due versi dello
  sbieco non sono uguali, e una cucitura in sbieco si corica.
- *A coppie* non è la correzione: sposta l'asimmetria dai fianchi ai centri, e quale stato va bene
  dipende dal capo.
- *Alternate* toglie l'asimmetria dappertutto: ruota e abito migliorano o restano nell'intervallo
  di oggi a tutte le taglie (tratto ripiegato al fianco della ruota: 60–104 mm contro 89–148), e
  sta nel budget. Le manca `corpetto-piega` 46, che non si ferma, e tutto il resto dei controlli.
  È la strada da riprendere, cominciando da quel caso: capire se è lo stesso ciclo al giromanica
  di D95 o un altro.
- La patch di *a coppie* è fuori dall'albero (cartella temporanea, non sopravvive a un
  riavvio): se serve ancora va rifatta da questa nota, sono circa 200 righe.

### Quinto giro: perché `corpetto-piega` 46 non si ferma con Alternate

Deciso dal coordinamento: la strada è `Diagonals::Alternate`, e D77 si può cambiare. Resta
da togliere l'unico dei 90 casi che cade. **Trovato dove e che cosa; non corretto.** Strumento:
`hem_probe` con `P_GARMENT=corpetto-piega P_SIZES=46 P_MOVERS=60,150,300` (le velocità lette dalla
GPU).

- **Dove.** Un vertice per lato, sul bordo libero del dietro, in fondo al giromanica: (±159,0,
  1177,6, 7,1), vertici 800 e 1145 del pezzo 1, non cuciti. È lo stesso punto che il commento di
  `bodice_rests_at_46` nomina già («a vertex a side at (±159, 1178, 7) wedged in a crease of 72°»).
- **Che cosa.** Vanno a 84–93 mm/s il destro e 58–62 il sinistro dal frame 60 al 300, senza
  spostarsi: da un frame all'altro nessun vertice del capo si muove più di 0,025 mm. È un salto
  fra due punti a ogni sotto-passo, quello di D95 e D96 (il vertice incuneato fra due pareti del
  campo della pelle nell'ascella). Subito sotto ci sono i due vertici cuciti di fianco a
  (±159,8, 1182,1, 22,8), a 8–12 mm/s. Tutto il resto del capo è fermo.
- **Non è il contatto tela–tela:** senza, gli stessi numeri. Non l'ho separato dai cardini; il
  bordo libero senza spostamento dice pelle, non flessione.
- **È un caso solo, su una causa nota.** Le altre otto taglie di `corpetto-piega` e il resto di
  `drape_golden` passano con Alternate (32 prove su 33). Oggi (`Same`) la 46 si ferma in 120 passi e quel vertice non
  è fra i più veloci; ma la prova ha da sempre un limite suo (`BODICE_WEDGED_STEPS`, 1290 passi)
  perché quel punto è al margine, e oggi alla 52 un vertice dello stesso bordo, a (−183, 1162, −21),
  va a 36 mm/s al frame 28. Alternate sposta la 46 dall'altra parte del margine.

**Prossimo passo, preciso.** Nel caso minimo di D96 (`crates/mou-sim/tests/cpu_crease.rs`) mettere
il vertice 800 di `corpetto-piega` 46 con la maglia Alternate: posizione, le due normali della
pelle che lo spingono e lo spostamento a inizio sotto-passo, letti da `Work::Disp` e dal campo.
Poi vedere quale delle tre condizioni di D96 non scatta (`n₁·n₂ < WEDGE_COS`, il segno della prima
passata, `WEDGE_SLACK_MM`). La regola si corregge lì, sul caso minimo, e non sul capo; nessuna
soglia di riposo si tocca. Poi, con Alternate acceso: i 90 casi, i nove trascinamenti, le prese
dell'orlo, i golden, `gpu/sim_abito_fall` (misurato 7,1–7,2 ms a macchina carica), le immagini, e
un test dell'abito a 44, 46 e 48 che oggi è rosso (cucitura del fianco oltre 110 mm all'indietro
fra vita e orlo: 165 alla 44; con Alternate all'orlo sta a z = −15, −9, −12).

### Sesto giro: la regola del cuneo non era nel prodotto; ripresa, cura la 46; Alternate resta spenta per un altro caso

**Il quinto giro partiva da una premessa sbagliata, mia.** La regola di D96 non è nel prodotto: fu
ritirata in T19b (`docs/DECISIONS.md`, «D96, esito di T19b: ritirata») e `collide.wgsl` e
`cpu::collide` di oggi non hanno nessun segno in `disp.w` né `WEDGE_COS`. Il codice vive solo sul
ramo locale `m4-t19b-wedge` (`efbe4dc`); la sua sostituta, D134, è scritta nel piano e mai fatta.
Non c'era quindi una condizione «che non scatta» da cercare: mancava la regola intera.

**Che cosa ho provato** (tutto fuori dal codice: l'albero è tornato quello di prima).
`Diagonals::Alternate` più la regola di D96 com'era sul ramo, senza ritocchi: `WEDGE_COS` 0,9 e
`WEDGE_SLACK_MM` 0,1, fissati allora sul caso minimo. Le quattro modifiche ai sorgenti di `mou-sim`
e le prove `gpu_collide.rs` e `pack.rs` del ramo si applicano pulite a oggi; `cpu_crease.rs` si
prende intero dal ramo. Parità CPU = WGSL: la regola è la stessa riga per riga nei due, e la prova
del ramo `a_sheet_wedged_in_an_open_crease_follows_the_cpu` passa a tolleranze invariate. Una
sola differenza di scrittura: il gioco è `0,05 × CLOTH_THICKNESS_MM` sulla CPU e `0.1` a mano nello
shader, uguali finché lo spessore resta 2 mm.

| Controllo, con Alternate e la regola | Esito |
| --- | --- |
| `corpetto-piega`, nove taglie | ferme in 176, 128, 120, 120, **120**, 144, 160, 136, 128 passi (la 46 senza regola non si ferma mai) |
| `drape_golden` (33 prove, 46 e 52 tenute a 300 passi invece di 1290) | 33 su 33 |
| Cucitura del fianco dell'abito, 44 / 46 / 48 (`side_seam.rs`, limite 110 mm) | 72 / 67 / 72 mm; oggi 165 alla 44: rosso |
| Abito 44: bordo all'indietro per lato, forcina più stretta | 89 mm e 69,3 mm (oggi 147 e 51,1); fermo in 392 passi (352) |
| `gonna-ruota` 44 | 75 mm e 60,2 mm (oggi 105 e 53,2); ferma in 360 passi (320) |
| Nove trascinamenti (uno nella suite, otto a parte) | nove fermi, 0 coppie incrociate |
| Prese dell'orlo, abito 44 e `gonna-ruota` 38 | 24 su 24 e 24 su 24 ferme e pulite |
| Dieci cadute di 10 s (`the_garments_fall_without_crossing_and_rest`) | passa: ferme, 0 coppie a ogni secondo; ma vedi sotto «dopo il riposo» |
| **90 casi** (`the_rest_without`) | **89 fermi, 0 coppie in tutti e 90; `abito-monospalla` 52 non si ferma** (1290 passi, rinuncia) |
| `mou-sim` intero, `--features gpu` | 342 passano; `gpu_state` vuole anche `test-util` (8 su 8 con) |
| `mou-core` intero in debug (157 file di prova) | 1027 passano; cadono tre file, tutti perché fissati sul taglio di oggi (sotto) |
| `gpu/sim_abito_fall` | **non misurato bene**: 14,6–16,5 ms al 95° con mediana 5,6–6,9, ma la GPU era divisa con altre prove, e nello stesso momento anche la build di oggi dà 14,8–16,6 (stamattina 6,85): è rumore. Vale ancora il 7,1–7,2 del terzo giro (anche quello a macchina carica); la regola non aggiunge dispatch |

Le immagini di abito e ruota alla 44, prima e dopo, guardate: nell'abito la cucitura del fianco
scende dritta e l'orlo non ha più il dietro infilato sotto il davanti; la ruota ha le stesse onde
tonde, un po' più simmetriche. Non salvate nel repository.

**Perché resta spenta: due fatti.** Il primo è di Alternate e non della regola (provato
togliendola); il secondo non viene dalla regola sulla maglia di oggi, ma con Alternate senza
regola non l'ho misurato.

1. **`abito-monospalla` 52 non si ferma.** Sei vertici del pezzo 1 sotto il braccio nudo, tre sul
   bordo libero (807, 808, 809) e tre subito dentro (1119, 1357, 1358), fra (175, 1147, −16) e
   (182, 1157, 14), vanno a 131–391 mm/s al passo 1200, poco prima della rinuncia, senza spostarsi
   (meno di 0,05 mm a frame). Con la regola e senza
   (`WEDGE_COS` a −2) gli stessi numeri. **Non è la pelle:** il campo lì vale 2,0 mm solo al 807, e
   3,6–11,0 mm agli altri cinque, che la pelle non tocca. È una toppa di triangoli piccoli vicino
   al bordo, schiacciata: spigoli di 6,6–11,1 mm contro 10–12 sulla carta. Senza contatto
   tela–tela lo stesso capo si ferma in 328 passi con zero incroci: è il contatto su una toppa
   compressa, non il cuneo. Ipotesi non provata: lo scambio fra due contatti di D184. Le altre otto taglie del
   monospalla si fermano. Misura: `hem_probe` con `P_GARMENT=abito-monospalla P_SIZES=52
   P_MOVERS=300`, che ora dice anche il campo della pelle e la tela vicina a ogni vertice veloce.
2. **Dopo il riposo tre capi su dieci si risvegliano.** Nelle cadute lunghe la velocità massima
   degli ultimi due secondi è 38,5 mm/s per `gonna-ruota` 38, 16,4 per l'abito 42 e 10,1 per la
   tuta 44 (ancora 7,7 all'ultimo passo). Oggi, stessa prova: al più 8,9 su tutti e dieci, e la
   ruota 38 a 3,1. Con la maglia di oggi più la regola: al più 8,9, la ruota 38 identica a oggi.
   Nel prodotto il capo fermo non viene più simulato, quindi non si vede finché non lo si
   risveglia; ma è il segno che il riposo con Alternate è meno quieto. Non cercato perché.

**La regola da sola, sulla maglia di oggi, non serve.** Oggi `corpetto-piega` si ferma già in 136,
136, 128, 136, 120, 144, 128, 208, 120 passi alle nove taglie: i «536 e 1000 passi» scritti in
`drape_golden.rs` sono di M4 e non valgono più (il limite `BODICE_WEDGED_STEPS` si può stringere a
300, a parte). Con la regola cambiano solo la 50 (136) e la 52 (136). Con la regola e la maglia di
oggi: 90 casi su 90 fermi e senza incroci (il più lento `abito-lungo` 50, 488 passi; oggi 472),
`drape_golden` 33 su 33, otto trascinamenti su otto, prese dell'orlo 24 su 24 e 24 su 24, cadute
quiete come oggi; ma la tuta 54 ha un
risveglio fra il riposo e gli ultimi due secondi (tratto quieto più lungo 268 passi contro 363).
Non vale un commit: serve solo insieme ad Alternate.

**Che cosa cambia nelle prove accendendo Alternate** (già scritto nella patch, perché non lo si
riscopra):

- `tests/common/sim_garment.rs` taglia i quadrati `Same` a mano e `drape_scene.rs` lo pretende
  con un `assert`: l'aiuto deve leggere `DRAPE_DIAGONALS`. Con quello `drape_scene` e
  `sim_mesh_golden` passano.
- **Colori dei triangoli: 13 su `gonna-ruota` 54, contro il criterio «≤ 12» di T06 del piano M4**
  (`sim_pack_golden`; gli ultimi tre colori hanno 3, 2 e 2 triangoli), e 11 dopo la compattazione
  contro 10. È D78 che va corretta, non solo D77: è lì che sta scritto «diagonali uguali», con lo
  scarto fra i due sbiechi dichiarato a 3,9 mm su 550.
- `app_cloth_no_alloc`: 8560, 11158 e 11585 blocchi a frame contro i limiti 7990, 10640 e 11070.
  Sono blocchi dentro wgpu, circa sei per dispatch: due dispatch in più a sotto-passo (12 colori
  invece di 10 sull'abito 44). I limiti sono «misura più 2%» e andrebbero rimisurati.
- `app_touch`, «la prova della prova»: l'abito 44 senza contatto non si incrocia più (0 coppie).
  L'abito 38 sì (262): la prova va spostata lì.

**Prossimo passo, preciso.** (1) `abito-monospalla` 52 con Alternate: leggere dalla GPU le righe
di `near` dei sei vertici (o rifare il capo sull'oracolo CPU con `touch::substep_seen`) e vedere
quali due contatti si danno il cambio sulla toppa schiacciata; la correzione va nel contatto e si
prova su un caso minimo (triangoli piccoli di bordo, compressi del 30%), non sul capo. (2) Capire
il risveglio della ruota 38 dopo il riposo, che con Alternate torna (era la ragione del ritiro di
D96, allora uguale con e senza regola). (3) Solo dopo: riapplicare la patch, rimisurare
`gpu/sim_abito_fall` a macchina ferma, e ripetere l'elenco. La patch intera (regola, Alternate,
prove, `side_seam.rs`) è fuori dal repository, da chiedere a chi coordina.

### Settimo giro: la scacchiera solo sui due pezzi di una cucitura lunga in sbieco

**La regola** (`scene::lattice`, per ora sul ramo locale `m8-lattice-per-piece`, non nel prodotto).
`Alternate` ai due pezzi di una cucitura `Join` che ha un lato lungo almeno 300 mm con la corda fra
32° e 58° dal drittofilo; `Same` a tutti gli altri. Si leggono solo il contorno e la tabella delle
cuciture: nessuna memoria e niente nel file. Niente regola del cuneo.

**Chi la prende**, nei tredici capi di `tests/golden` alle nove taglie (`lattice_golden.rs`): i due
pezzi della gonna di `abito` (cucitura N, 539–542 mm a 45,0°), `abito-lungo` (O, 838–842 mm a
37,8–38,0°), `abito-monospalla` (R e S, 419–422 mm a 44,4–45,6°) e i due di `gonna-ruota` (A,
540–542 mm a 45°). Nessun altro, e sempre gli stessi pezzi a tutte le taglie. La cucitura lunga più
vicina a un limite ne dista 5,8° (`abito-lungo`; poi il cavallo dei pantaloni 50, 385 mm a 25,7°,
e `corpetto-manica` 54, 364 mm a 70,1°); fra le cuciture in banda la più lunga delle corte è di
207 mm e la più corta delle lunghe di 419.

**Continuità.** Con la taglia: misurata, la scelta non cambia mai. Con una linea trascinata: la
scelta è funzione del solo documento, quindi niente isteresi (un file riaperto darebbe una maglia
diversa da quella della sessione). Se una cucitura attraversa un limite i due pezzi cambiano maglia
in quel momento, quando comunque vengono rifatti perché il contorno è cambiato, e la caduta fa un
gradino. Quanto è alto, misurato con le due maglie sullo stesso capo (`hem_probe`, `P_SEAM=1`,
taglia 44): a 45° (abito) la cucitura va indietro di 165 mm con `Same` e di 72 con la scacchiera;
a 38° (`abito-lungo`, 838 mm di cucitura) di 122 e di 85, cioè 37 mm all'orlo. Ai limiti, 32° e
58°, non l'ho misurato: mi aspetto meno che a 38°, ma è una stima. È il limite noto della regola.

**Misure** (GPU, copia privata dell'albero: le misure su `aa26c0c`, i controlli finali su
`752e531`; «oggi» = `Same` ovunque).

| | oggi | regola per pezzo |
|---|---|---|
| cucitura di fianco dell'abito, 44/46/48 | 165 mm alla 44 (144–166) | 72 / 66 / 73 mm |
| abito 44: dietro piegato sotto, pizzico, riposo | 147 mm, 51,1, 352 | 89 mm, 69,2, 392 |
| ruota 44: lo stesso | 105 mm, 53,2, 320 | 75 mm, 60,2, 360 |
| 90 casi | 90 fermi, 0 incroci | 90 fermi, 0 incroci (il più lento `abito-lungo` 48 e 50, 480) |
| `abito-monospalla` 52 | 328 | 320 (con la scacchiera ovunque non si fermava) |
| `corpetto-piega` 46 | 136 | 120, senza regola del cuneo |
| `drape_golden` | 33 su 33 | 33 su 33 |
| otto trascinamenti | fermi, 0 incroci | fermi (226–406 passi), 0 incroci |
| orlo tirato su, abito 44 e ruota 38 | 24 e 24 | 24 su 24 e 24 su 24, 0 incroci |
| capi che senza contatto si incrociano | sei (abito 38, 40, 44, 46, 48; ruota 40) | due (abito 38, 262 coppie; `abito-lungo` 54, 15) |
| colori dei triangoli | 10 al più | 11–12 su abito e ruota, 13 su `gonna-ruota` 54 |

Tempo di una caduta dell'abito 44 (`headless --until-still`), dieci giri alternati dei due binari
**con la macchina occupata da altre prove** (il valore a macchina ferma di oggi è 7,5 ms al 95°):
mediana del passo 6,52 ms oggi e 5,68 con la regola; 95° 14,8 e 12,5. Quindi non più lento, ma il
«meno di 8 ms» in assoluto non si è potuto misurare. Blocchi per frame in `app_cloth_no_alloc`
(release): 1 496, 1 820 e 1 885 contro 1 372, 1 696 e 1 759: 124–126 in più, cioè i 120 dispatch
dei due colori in più (1,04 blocchi l'uno); con `debug_assertions` 8 560, 11 158 e 11 585.

**Il risveglio dopo il riposo: causa trovata, è la pelle e non la maglia**
(`what_wakes_after_the_rest`, cadute di 600 passi). C'è anche senza regola del cuneo, e non è un
risveglio del capo: è **un vertice solo che in un sottopasso si sposta di 0,013–0,024 mm**, a
2,00–2,07 mm dalla pelle, e la velocità, che è lo spostamento del sottopasso per 1 800, lo legge
come 13–43 mm/s. Nessun vicino si muove (meno di 0,001 mm) e il contatto fra tessuti non spinge
nessun vertice del capo.

Sulla ruota 38 (passo 548, vertice 1012, in vita; `W_SPLIT=548,1012` rifà il sottopasso
sull'oracolo CPU passata per passata, e la somma è quella della GPU alla quinta cifra): a ogni
sottopasso il nastro della vita (`bands`) porta il vertice 1,22 mm dentro la pelle e la pelle
(`collide`) lo riporta fuori di 1,25. Nei sottopassi fermi e in quello dello scatto il nastro dà
la stessa spinta (differenza 0,00002 mm); cambia la risposta della pelle, di (−0,0157 −0,0037
+0,0129) mm, cioè lo scatto intero. Il punto in cui il nastro lascia il vertice è alla cella
(68,559 175,266 **36,00000**) del campo della pelle: su un piano di nodi della griglia. La
pendenza del campo è la derivata dell'interpolazione trilineare, che lungo un asse è costante
dentro la cella e **salta sul piano dei nodi**: lì la componente z passa da 0,75497 a 0,62445
(−17%) per uno spostamento di 0,00003 mm, la normale gira di 5,6° e la correzione di
1,25 mm cambia di 0,02. Dopo lo scatto il vertice è dall'altra parte del piano, dove la normale lo
rimanda indietro: da qui il periodo di due sottopassi, che si smorza dello 0,5% a sottopasso.
Il vertice arriva sul piano per lo scorrimento lento del capo fermo (circa 1 mm in 250 passi).

Quindi la causa è in `collide` (uguale in `collide.wgsl` e `cpu::collide`, che leggono la stessa
pendenza di `SdfGrid::sample_slope`), c'è con qualunque maglia, e la maglia decide solo quali
vertici capitano su un piano di nodi (uno ogni 6 mm). **Correzione possibile, non fatta**: una
pendenza continua, per esempio le differenze centrali del campo a mezzo passo (sei campioni in
più per vertice), nei due posti insieme; cambia la normale della pelle ovunque e va provata con
l'elenco intero, a partire da `gpu_collide.rs`.

Sulle 36 cadute dei quattro capi che cambiano maglia:

| | oggi | regola per pezzo |
|---|---|---|
| cadute con un passo oltre 10 mm/s dopo il riposo | 3 (abito 50 e 54, `abito-lungo` 50) | 7 (`abito-lungo` 38 e 46, monospalla 42, 50, 54, ruota 38 e 48) |
| passi oltre il limite | 5 | 11 |
| il più veloce | 38,2 mm/s | 43,3 mm/s |
| vertici insieme, spostamento nel passo | fino a 5, 0,43 mm | sempre 1, 0,074 mm al più |
| dal riposo alla fine, il vertice che va più lontano | mediana 1,05 mm, massimo 3,14 | mediana 0,96, massimo 2,52 |

Nelle dieci cadute della prova lunga: nessuna oggi, due con la regola (ruota 38 a 38,5 mm/s,
monospalla 42 a 40,0); l'abito 42, che con la scacchiera ovunque andava a 16,4 mm/s, resta fermo (2,6). Quindi lo scatto esiste già oggi ad altre
taglie, e con la regola è più frequente (7 contro 3 su 36, che su questi numeri non è una
differenza sicura) e più piccolo. Nel prodotto non si vede: il capo fermo non viene più calcolato.

**Accesa** dal coordinatore in `15d3f57`: lo scatto della ruota 38 è un vertice per 0,02 mm, non
si vede, ed è accettato. Resta da rimisurare `gpu/sim_abito_fall` a macchina ferma; la pendenza
continua della pelle è un lavoro a parte, che toglie lo scatto anche a `Same`.

### Ottavo giro: i limiti della regola spostati dopo la revisione, e la scelta in un gesto

**In un gesto.** Non serviva una memoria: la scelta si legge in `DrapeScene::begin`, e una
costruzione parte solo da un tavolo fermo e senza gesti aperti (D68, D69). Mentre si trascina
niente si costruisce e la maglia di ogni pezzo resta quella letta prima (`DrapeScene::cuts`); al
rilascio si rilegge dal tavolo com'è. `lattice_gesture.rs`: venti aggiornamenti di un fianco
trascinato, nessuna costruzione e maglia ferma; alla fine la maglia e i triangoli sono quelli di
un motore nuovo con lo stesso corpo.

**Il gradino, misurato.** Abito 44, il drittofilo dei due pezzi della gonna girato in modo che la
cucitura di fianco (539 mm) penda dell'angolo dato, e la maglia forzata nei due modi (modifica di
prova in `drape.rs`, non nel codice): quanto la cucitura va indietro fra vita e orlo, mm.

| pendenza | 25° | 26° | 27° | 28° | 30° | 32° | 35° | 38° | 45° | 58° | 60° | 62° | 65° | 70° | 75° | 80° |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `Same` | 71 | 78 | 77 | 80 | 81 | 81 | 113 | 132 | 164 | 157 | 171 | 164 | 68 | 84 | 140 | 149 |
| scacchiera | 76 | 68 | 58 | 64 | 53 | 53 | 59 | 65 | 71 | 72 | 66 | 84 | 24 | 33 | 88 | 27 |
| gradino | −5 | 10 | 19 | 16 | 28 | 28 | 54 | 67 | 93 | 85 | 105 | 80 | 44 | 51 | 52 | 122 |

Avvertenze. Con il drittofilo girato di 10° e più questi capi non si fermano nei 1 290 passi (lo
stato misurato è quello dell'ultimo passo), quindi i numeri hanno qualche millimetro di rumore
(27° contro 28°). Oltre 65° il giro mette in sbieco anche il centro del pezzo, e la misura non è
più della sola cucitura. Il gradino non è simmetrico attorno a 45°: verso la trama resta grande.

**I limiti nuovi.** Erano 32°, 58° e 300 mm: a 2° dalle cuciture di una gonna a sei teli (30° e
60°), con un gradino di 85 mm a 58°, e sulla cucitura di una mini a ruota.
- 28°: fra il cavallo dei pantaloni (25,7° al più, taglia 50) e i sei teli. Gradino 16 mm.
- 63°: fra i sei teli e le cuciture lunghe delle maniche (66,7° al meno, `corpetto-manica` 52,
  288 mm). Qui il gradino c'è ancora (fra 44 e 80 mm): è un posto vuoto, non uno dove la maglia
  non conta. Più su entrerebbero le maniche, e con loro i corpetti.
- 250 mm: 43 mm sopra la cucitura di manica più lunga in banda (207) e 50 sotto la mini.
  **Il gradino sulla lunghezza non l'ho misurato**: non c'è un capo con una cucitura di 250 o di
  300 mm in sbieco, e girare il drittofilo non la accorcia. Una stima dalla misura a 45°: sulla
  cucitura di 539 mm dell'abito, 250 mm sotto la vita le due maglie differiscono di 29 mm (83
  contro 54 verso dietro). Una gonna che finisce lì ha meno peso sotto, quindi a 250 mm il
  gradino dovrebbe essere di 30 mm o meno.

Con i limiti nuovi i pezzi scelti nei tredici capi alle nove taglie sono gli stessi di prima
(`lattice_golden.rs`), quindi le maglie e tutte le misure del settimo giro valgono ancora. La
cucitura lunga più vicina a un limite ora dista 2,3° (prima 5,8°).

`lattice_props.rs`, `astride_the_limits`: cuciture a 0,1° e a 1 mm da una parte e dall'altra di
ogni limite, e con un lato per parte (conta come in sbieco, per tutti e due i pezzi).

## Il profilo a onde (2026-12-27): sono le corde e la scacchiera della maglia, si cura nel disegno

Difetto: nelle foto di `gonna-ruota` e `abito` alla 44 il profilo di destra fa piccole onde
irregolari per tutta la lunghezza, quello di sinistra no.

**Il numero.** Il profilo (il punto più in fuori riga per riga) meno la parabola dei minimi quadrati
su 30 mm sopra e sotto; scarto quadratico medio di ciò che resta. Dalle foto, con 0,07 mm circa di
rumore dei pixel (`skirt_profile.rs`), sinistra / destra, mm:

| | Tela | Jeans | Lana | Seta | Jersey |
|---|---|---|---|---|---|
| ruota, prima | 0,07 / **0,21** | 0,08 / **0,22** | 0,08 / **0,21** | 0,09 / 0,15 | 0,08 / 0,10 |
| ruota, dopo | 0,08 / 0,10 | 0,09 / 0,10 | 0,08 / 0,09 | 0,08 / 0,13 | 0,07 / 0,08 |
| abito, prima | 0,09 / **0,21** | 0,10 / **0,19** | 0,09 / **0,21** | 0,21 / 0,17 | 0,11 / 0,09 |
| abito, dopo | 0,12 / 0,09 | 0,11 / 0,09 | 0,11 / 0,08 | 0,17 / 0,09 | 0,13 / 0,07 |

**Non è il lato del capo.** Vista allo specchio (l'occhio dall'altra parte) l'onda passa a
sinistra, con gli stessi numeri: conta che stoffa sta sul profilo. A sinistra il profilo corre accanto
alla cucitura, in pieno sbieco, lungo una diagonale della maglia; a destra il colmo della piega taglia
le colonne. Quindi né cucitura né riposo interrotto. Lista dei lati della maglia sul profilo: a destra
passa da una colonna alla vicina ogni 30–45 mm, che è la lunghezza dell'onda.

**Due cause, tutte e due della maglia da 15 mm:**

1. **Le corde.** Il profilo di una piega di raggio R è una catena di lati, che sta fino a `h²/8R`
   dentro il colmo (0,6 mm a 50 mm di raggio).
2. **La scacchiera (D188).** I nodi con otto vicini stanno in fuori sul colmo e quelli con quattro in
   dentro: correlazione con la curvatura −0,82…−0,94 e +0,77…+0,95, in media quadratica 0,2–0,45 mm, circa
   `h²/20` per la curvatura. In `bend` i cardini lungo i fili leggono la curvatura solo nei nodi con
   quattro vicini, e il capo la scarica sugli altri.

**Prova e controprova.** Un foglio su un cilindro di 50 mm con un'increspatura di 0,5 mm
(`cloth_smooth.rs`): disegnato com'è, il profilo sbaglia di 0,63, 0,57 e 0,50 mm con i fili a 0°, 12° e
27° dall'asse e di 0,12 con i fili a 45°, che è il caso della cucitura.

**Correzione provata nel solutore e scartata.** Dare a ogni nodo la sua metà dei cardini (stesso
numero, stesso costo) porta l'increspatura da 0,23 a 0,11 mm sulla ruota in Tela e a 0,08 in Jeans, ma
solo da 0,26 a 0,21 in Jersey, dove la fa la stoffa che non si allunga. Le corde restano, e cambiano le pieghe di ogni
capo in sbieco: si sarebbe dovuto ritarare D202 per una cosa che non è della stoffa.

**Correzione fatta: nel disegno (D204).** `cloth_smooth.wgsl` toglie ai nodi la sola onda più corta
della maglia e disegna ogni triangolo come nove, su una superficie curva che passa per i nodi. La
simulazione non lo sa: posizioni, creste, aree, riposo, cuciture e incroci sono gli stessi di prima.

**Che cosa resta.** I lati con i due capi sul bordo di un pezzo restano dritti: l'orlo e il profilo
che cade proprio su una cucitura sono ancora corde di 15 mm. Le pieghe strette di Seta e Jersey che
entrano nel profilo sono della stoffa e non si toccano.

## Le increspature in sbieco al fianco (2026-12-29): non sono nella stoffa, si curano nel disegno

Difetto: sulle gonne in tela, accanto alla cucitura di fianco e sotto l'anca, una fila di piccole
increspature regolari.

**Il numero.** Altezza di ogni nodo sulla superficie quadratica dei vicini entro 30 mm sulla carta,
nodi sotto la vita; media quadratica / massimo, mm:

| | Tela 38 / 44 / 54 | Seta | Jeans |
|---|---|---|---|
| abito | 0,48 / 0,42 / 0,45 (max 3,4 / 2,6 / 2,7) | 0,73 / 0,66 / 0,67 (4,8) | 0,24 / 0,27 / 0,24 (0,9) |
| chemisier | 0,49 / 0,43 / 0,45 (max 3,4 / 2,7 / 2,7) | 0,73 / 0,64 / 0,69 (4,9) | 0,24 / 0,28 / 0,24 (0,9) |
| ruota | 0,49 / 0,38 / 0,44 (max 3,8 / 1,8 / 2,8) | 0,83 / 0,70 / 0,81 (4,9) | 0,26 / 0,26 / 0,26 (1,0) |

`gonna` in questa sonda finisce accartocciata (i suoi incroci sono noti dal terzo giro): non conta.
I massimi stanno sul telo dietro, su due o tre file di nodi parallele alla cucitura, a pieno sbieco.
**Lungo** la fila i nodi stanno in riga; è **attraverso** che l'altezza cambia segno a ogni fila
(10,6 mm): sono i lati di un poligono, non onde.

**Una cosa alla volta** (chemisier 44, Tela; oggi 0,427 / 2,65):

| Prova | media / massimo | |
|---|---|---|
| contatto spento; 12 s di attesa | 0,427 / 2,65; 0,427 / 2,66 | esclusi |
| crescita in 6 s | 0,425 / 2,43 | esclusa |
| compressione ×10, ×100, ×1000 | 0,487 / 3,30…3,39 | esclusa |
| sbieco ×0,1 … ×10 | 0,404…0,433 | escluso |
| 15, 60, 120 sotto-passi | 0,402 / 0,449 / 0,455 | esclusi |
| senza la rigidezza delle cuciture | 0,312 / 1,98 | sposta la piega |
| flessione ×0,5, ×2, ×4 | 0,602 / 0,331 / 0,282 | segue il raggio della piega |
| passo 12, 10, 7,5 mm | 0,244 / 0,235 / 0,239 | segue la maglia |

**Che cos'è.** Accanto alla cucitura la tela fa una piega vera, di circa 15 mm di raggio: con il passo
a 10 e 7,5 mm il raggio resta quello (3,7° al mm). La scacchiera (D188) in sbieco si piega solo sulle
file dei nodi con otto vicini, a 21 mm: la piega sono due file, 93° e 54°. Fra due nodi di una fila il
disegno prendeva punto e normale dal lato che la attraversa, che ha i capi sulle file accanto: la
normale oscillava a ogni nodo, ogni 21 mm. È quello che si vedeva. Nella stoffa del solutore, lungo la
piega, l'altezza cambia di 0,7 mm (mediana; 1,1 al 90%).

**Cura (`cloth_smooth.wgsl`).** Attorno a un nodo con tutti i vicini il capo è la spline a scatola
quadratica delle quattro direzioni della maglia (Zwart–Powell): dove i nodi sono in riga lungo un
filo o una diagonale la superficie è dritta in quel verso, qualunque sia la piega, e l'onda della
scacchiera vale zero dappertutto. Il solutore non cambia: posizioni, onde dell'orlo, cuciture e riposo
sono gli stessi. Oscillazione della normale lungo le pieghe, 90% / peggiore (`bias_fold.rs`):

| | abito 38 | 44 | 54 | 44 Seta | ruota 44 | ruota 44 Seta |
|---|---|---|---|---|---|---|
| prima | 26° / 43° | 15° / 26° | 20° / 28° | 40° / 51° | 9° / 17° | 17° / 25° |
| dopo | 4° / 9° | 5° / 8° | 6° / 9° | 4° / 7° | 4° / 5° | 5° / 6° |

**Provate prima e scartate.** Normali mediate sulle due file (Sobel): 15,7° → 14,5°. La spline che
finisce di colpo dove mancano i vicini: il profilo della ruota in Lana andava da 0,08 a 0,25 mm; ora
accanto al bordo si usa la cella del nodo vicino, e sta a 0,07.
