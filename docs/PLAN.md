# Piano tecnico — Moulage digitale (competitor CLO3D)

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Nov 13, 2026

## Visione e principi

L'obiettivo è un software di moulage digitale: si tracciano linee su un manichino 3D e il software genera il cartamodello vero, senza saper disegnare. La prima fase serve a un uso personale; la direzione è diventare un competitor di CLO3D.

Principi tecnici, validi dal primo commit:

- **Low-level dove conta.** Core in Rust con wgpu fin dal giorno 1: geometria, simulazione e rendering condividono lo stesso device GPU, senza copie CPU↔GPU.
- **Data-oriented.** Strutture SoA (array separati per posizioni, normali, ecc.), indici u32, niente allocazioni nel loop per frame.
- **Incrementale.** Ogni modifica ricalcola solo ciò che dipende da essa (grafo di dipendenze con cache). È questo, più del linguaggio, che permette di scalare.
- **Misurato.** Nessuna ottimizzazione senza benchmark; i benchmark girano in CI e bloccano le regressioni oltre il 10%.

Cosa NON ottimizziamo presto: l'interfaccia React, la vista 2D del cartamodello (SVG va benissimo all'inizio) e il rendering fotorealistico. Sono parti sostituibili, quindi lì conta la velocità di sviluppo.

Decisione aperta: licenza. MIT/Apache-2.0 favorisce l'adozione; AGPL impedisce che un concorrente chiuda il codice in un servizio cloud.

## Architettura a strati

Il sistema ha tre strati, e il core non sa nulla dell'interfaccia.

1. **Core Rust**: modello dati, geometria, cartamodello, simulazione, renderer. Tutto su un unico `wgpu::Device`.
2. **Bridge**: `wasm-bindgen` sul web, comandi Tauri sul desktop. Espone un'API a comandi: la UI invia comandi tipizzati, il core risponde con eventi e uno snapshot dello stato che la UI deve mostrare.
3. **UI React + TypeScript**: solo presentazione (pannelli, slider, vista 2D). Nessuna logica geometrica.

Ciclo per frame del core:

1. Input (raggi di picking, gesti) → comandi.
2. I comandi modificano i **dati sorgente** e segnano come "sporchi" i derivati.
3. Il grafo incrementale ricalcola solo i derivati sporchi (pezzi, appiattimento, triangolazione), sul thread pool.
4. N sottopassi di simulazione in compute shader.
5. Render dallo stesso buffer di posizioni scritto dalla simulazione.

Il renderer sta dietro un trait `Renderer`, così si può sostituire o affiancare (per esempio un path tracer per le immagini finali) senza toccare il resto.

## Stack tecnologico

Tutto il calcolo sta in Rust; JavaScript serve solo all'interfaccia.

| Area | Scelta | Perché |
| --- | --- | --- |
| Linguaggio core | Rust (edition 2024) | Prestazioni native, compila in WASM e nativo dallo stesso codice |
| GPU | wgpu + shader WGSL | WebGPU nel browser, Vulkan/Metal/DX12 su desktop |
| Matematica 3D | glam | Vettori SIMD, standard nell'ecosistema |
| Algebra sparsa | faer | Cholesky/LU sparse veloci per appiattimento e geodetiche |
| Triangolazione 2D | spade | Delaunay vincolata, robusta |
| Predicati robusti | robust | Test geometrici esatti, evita errori nei tagli |
| Offset poligoni | i_overlay o clipper2 | Margini di cucitura e booleane |
| Export | printpdf, SVG proprio, crate dxf | PDF per stampa, DXF per plotter |
| Serializzazione | serde + postcard | JSON leggibile per il progetto, binario compatto per i blob |
| Tipi condivisi | specta o ts-rs | Genera i tipi TypeScript dai tipi Rust |
| UI | React + TypeScript + Vite | Veloce da sviluppare, sostituibile |
| Desktop | Tauri 2 | Stessa UI, core nativo |
| Profiling | tracing + Tracy, timestamp query wgpu | Tempi CPU e GPU per ogni fase |
| Test e benchmark | cargo test, proptest, insta, criterion | Invarianti, snapshot, regressioni di velocità |

Cambio rispetto alla prima idea: niente geometry-central in C++. Le parti che servono (geodetiche, appiattimento) si scrivono in Rust, così il core resta un solo linguaggio e compila in WASM senza Emscripten.

## Struttura del repository

Un workspace Cargo con un crate per responsabilità; le dipendenze vanno solo verso il basso.

```
moulage/
  crates/
    mou-math/      numerica, tolleranze, unità (mm)
    mou-mesh/      half-edge, attributi SoA, BVH, picking
    mou-geodesic/  percorsi sulla superficie
    mou-pattern/   curve, pezzi, appiattimento, operazioni 2D, margini
    mou-sim/       XPBD, compute shader, collisioni
    mou-render/    renderer wgpu dietro il trait Renderer
    mou-io/        formato .mou, import OBJ/glTF, export PDF/SVG/DXF
    mou-core/      stato, comandi, undo, grafo incrementale, loop
    mou-wasm/      bridge wasm-bindgen
  apps/
    web/           React + Vite
    desktop/       Tauri 2 (riusa apps/web)
  assets/          avatar base, preset tessuti
  tests/golden/    capi di riferimento e risultati attesi
  benches/
  .github/workflows/
```

Regole: `unsafe` solo in `mou-render` e `mou-sim` (interfaccia GPU), lint condivisi a livello di workspace, clippy pedantic in CI.

## Modello dati e formato file

Si salvano solo le intenzioni del designer; tutto il resto si ricalcola. Questa scelta tiene i file piccoli e permette di cambiare gli algoritmi senza rompere i progetti.

**Dati sorgente (salvati):**

- **Avatar**: id del corpo base + mappa delle misure.
- **Curve**: punti di controllo come `SurfacePoint { face, baricentriche }` sul corpo base, tipo di tratto (geodetico o spline).
- **Pezzi**: definiti dai cicli chiusi di curve, più le impostazioni del pezzo (tessuto, angolo del drittofilo, simmetria).
- **Cuciture**: coppie di tratti di bordo con verso.
- **Operazioni 2D**: lista ordinata (svasatura, arricciatura, agio, pince).
- **Tessuti**: parametri fisici e aspetto.

**Derivati (mai salvati):** mesh tagliata, pezzi 3D, pezzi appiattiti, margini, mesh di simulazione, buffer GPU.

Decisione chiave: **un'unica topologia del corpo per tutte le taglie**, deformata solo con morph. Così gli id delle facce restano stabili e le linee seguono il corpo quando cambiano le misure. È anche la base per lo sviluppo taglie (grading).

Identificativi stabili con slotmap generazionali. Undo/redo come log di comandi con comando inverso, più uno snapshot ogni 50 comandi.

File `.mou`: archivio zip con `manifest.json` (versione dello schema), `project.json` (dati sorgente) e `blobs/` binari opzionali. Ogni cambio di schema ha una migrazione testata.

## Core geometrico

È la parte su cui poggia tutto: deve essere robusta prima ancora che veloce.

- **Mesh**: half-edge con attributi in array separati (`Vec<Vec3A>` per posizioni, ecc.), handle generazionali, indici u32.
- **BVH**: costruzione SAH a bin, nodi appiattiti da 32 byte, refit (non ricostruzione) quando cambiano le misure. Obiettivo: un raggio in meno di 0,1 ms.
- **Picking**: raggio dalla UI → `SurfacePoint` (faccia + coordinate baricentriche).
- **Tratti geodetici**: Dijkstra sul grafo degli spigoli come prima approssimazione, poi raddrizzamento esatto sulla striscia di facce attraversata (algoritmo del funnel sulle facce "srotolate"). Risultato: il percorso più breve vero, non quello a zig-zag sugli spigoli.
- **Tratti morbidi**: spline Catmull-Rom tra i punti di controllo, riproiettata sulla superficie con la BVH (punto più vicino). Serve per scolli e giromanica.
- **Snap ai riferimenti**: linee di riferimento del corpo (centro davanti/dietro, seno, vita, fianchi, fianco, spalla) definite sul corpo base.
- **Taglio**: i vertici delle curve vengono inseriti nella mesh (split di spigoli e facce) con predicati esatti; poi flood fill delle facce delimitate → un pezzo 3D per regione.
- **Agio**: il pezzo 3D viene staccato dal corpo lungo la normale di un valore in mm, con smoothing per evitare pieghe artificiali.

## Appiattimento e cartamodello

Qui si decide se il capo si può davvero tagliare e cucire: è la funzione più importante dell'intero progetto.

**Appiattimento:**

1. LSCM (conforme, minimi quadrati sparsi con faer) come punto di partenza.
2. ARAP, 10–20 iterazioni locale/globale, per conservare le lunghezze: il tessuto non si allunga quanto una gomma.
3. Metrica di distorsione per triangolo (valori singolari σ1, σ2), visualizzata come mappa di colore.
4. **Pince automatiche**: dove la distorsione d'area supera una soglia (per esempio sul seno), si taglia dal bordo verso il punto critico e si ri-appiattisce. La pince risultante appare come triangolo sul cartamodello.

Obiettivo di precisione: errore sulle lunghezze di bordo sotto lo 0,5%; due bordi da cucire insieme differiscono al massimo di 2 mm (salvo agio voluto, mostrato in mm).

**Operazioni 2D** (le tecniche classiche di modellistica, automatiche): taglia e apri per svasare, allungamento di un bordo per arricciare, agio, volant a cascata (cerchio o spirale il cui bordo interno ha la lunghezza della linea di attacco), simmetria del mezzo pezzo, drittofilo ruotato in verticale.

**Generazione del cartamodello:** semplificazione del bordo (Douglas-Peucker a 0,2 mm) → curve di Bézier cubiche → margine di cucitura (1 cm di default, modificabile per bordo) → tacche alle estremità delle cuciture e ogni 10 cm per allineare → etichette (nome pezzo, taglia, "taglia 2 in specchio") → freccia del drittofilo.

**Export:** PDF su A4 da unire con segni di sovrapposizione e un quadrato di prova di 10 cm per verificare la scala di stampa; PDF A0 per copisteria; SVG; DXF-AAMA per i plotter industriali più avanti.

Numeri: si lavora in mm; f64 per la geometria 2D del cartamodello, f32 sulla GPU.

## Simulazione del tessuto

La simulazione parte approssimata e diventa precisa per gradi; l'architettura invece è già quella definitiva.

**Mesh di simulazione:** i pezzi 2D vengono triangolati (Delaunay vincolata) con lato di circa 10 mm, poi 5 mm. Ogni pezzo viene posizionato attorno all'avatar in punti di disposizione (davanti, dietro, maniche), come in CLO.

**Vincoli XPBD:**

- Stiramento per triangolo, con parametri diversi per trama, ordito e sbieco.
- Flessione isometrica (bending quadratico) per pieghe credibili.
- Cuciture: distanza zero tra vertici corrispondenti, stretta gradualmente nei primi secondi.
- Spilli (vertici fissati).
- Collisione con l'avatar tramite SDF 3D (texture 128³, ricalcolata quando cambiano le misure), con spessore e attrito.
- Autocollisione e più strati (fodera, giacca sopra camicia): fase successiva, con hash spaziale su GPU.

**Pipeline GPU per sottopasso:** predizione → vincoli risolti per colori del grafo (Gauss-Seidel parallelo) → collisioni → aggiornamento velocità. 10–20 sottopassi per frame, passo fisso, risultati deterministici. Le posizioni stanno in un buffer di storage che il renderer usa direttamente come vertex buffer.

**Tessuti:** densità (g/m²), stiramento trama/ordito, taglio, flessione, attrito. Preset iniziali: cotone, denim, seta, jersey, lana. In seguito parametri misurati su tessuti veri con test semplici (flessione a sbalzo, trazione): è il vantaggio competitivo vero di CLO.

## Renderer wgpu

Un renderer piccolo e mirato, non un motore generico: poche migliaia di righe.

- **Passate:** shadow map direzionale (2048²), passata principale forward con MSAA 4x, passata delle linee sopra il corpo (linee spesse in screen-space, depth test con bias), contorno di selezione.
- **Shading:** avatar opaco neutro; tessuto con GGX + sheen di Charlie (velluto, raso, jersey), texture in scala reale (cm), lato interno del capo con colore diverso.
- **Normali** ricalcolate in compute shader dopo ogni passo di simulazione.
- **Camera:** orbita, pan e zoom con mouse e gesti touch.
- **Vista 2D del cartamodello:** all'inizio in SVG nella UI, perché sono solo polilinee fornite dal core; passa su GPU solo se diventa lenta.

Obiettivo: 60 fps su GPU integrata da portatile, con avatar e capo per un totale di circa 200 mila triangoli.

## Interfaccia e piattaforme

La stessa UI React gira su web e desktop; il core è l'unica fonte di verità.

**Modalità di lavoro:** Avatar → Linee → Pezzi → Cartamodello 2D → Simula. Undo/redo ovunque. Tablet e stylus sono di prima classe (pointer events), perché tracciare linee sul corpo è più naturale con una penna.

**Web:**

- Build `wasm32-unknown-unknown` con wasm-bindgen; il canvas usa WebGPU.
- La simulazione richiede compute shader, quindi serve un browser con WebGPU; senza, si mostra un messaggio chiaro (nessun fallback WebGL).
- I thread WASM richiedono gli header COOP/COEP: si servono con questa configurazione.

**Desktop (Tauri 2):**

- Versione 1: la stessa build web dentro la webview di Tauri, con WebGPU della webview. Zero codice in più.
- Versione 2: core nativo con superficie wgpu nativa sotto la webview trasparente. Più veloce, ma l'integrazione è delicata (vedi Rischi).

I tipi dei comandi e degli eventi si generano da Rust a TypeScript, così UI e core non vanno mai fuori sincrono.

## Avatar e misure

Il corpo base è un asset strategico: va fatto bene una volta sola.

- **Base**: mesh MakeHuman (licenza libera), ritopologizzata in quad puliti da circa 20 mila vertici, in A-pose. Niente SMPL, la cui licenza non permette uso commerciale.
- **Morph per misure**: altezza, seno, sottoseno, vita, fianchi, spalle, lunghezza braccio, cavallo. I pesi dei morph si risolvono con minimi quadrati per centrare le circonferenze misurate lungo anelli definiti sul corpo. Obiettivo: ±5 mm sulle misure principali.
- **Riferimenti**: anelli e linee fissi sulla topologia (scollo base, seno, vita, fianchi, giromanica, punto spalla, centro davanti/dietro). Servono per lo snap, per le misure e per il grading.
- **Tabelle taglie**: taglie italiane 38–54 come preset, più misure personalizzate.
- **Più avanti**: skinning per pose e animazione (passerella), corpo maschile e bambino.

## Budget di performance

Ogni operazione ha un tempo massimo, verificato da un benchmark in CI. I valori sono obiettivi iniziali, da rivedere con i primi dati reali.

| Operazione | Budget | Dove |
| --- | --- | --- |
| Picking di un raggio | < 0,1 ms | CPU |
| Tratto geodetico tra due punti | < 2 ms | CPU |
| Ritaglio e pezzi dopo una modifica a una linea | < 16 ms (interattivo mentre trascini) | CPU, thread pool |
| Appiattimento di un pezzo da 5 mila triangoli: anteprima (ciò che si vede mentre si trascina) | < 20 ms | CPU |
| Appiattimento di un pezzo da 5 mila triangoli: forma assestata (ciò che si stampa), a unità di lavoro che non superano il frame | < 60 ms | CPU |
| Fenditura di una pince (`pattern/dart_slit`) | < 1 ms | CPU; proposta non collegata al prodotto (M3-T38) |
| Orlo allungato di un pezzo che si apre a ventaglio (`pattern/hem_fanned`) | < 1 ms | CPU |
| Proposta di pince (`pattern/dart_proposal`) | < 150 ms | CPU; proposta non collegata al prodotto (M3-T38) |
| Rigenerazione completa di 20 pezzi | < 150 ms | thread pool |
| Simulazione per frame (capo da 50 mila vertici, 15 sottopassi) | < 8 ms | GPU |
| Render per frame | < 6 ms | GPU |
| Agio: campo di spostamento del corpo, ricalcolato quando cambia la forma (`body/ease_field`) | < 6 ms | CPU |
| Agio: applicazione al corpo (`body/ease`) | < 0,5 ms | CPU |
| Agio: gambe del capo, che cadono dritte (`body/legs`) | < 0,5 ms | CPU |
| Agio: aggiornamento della scena mentre cambia (`scene/body_update_ease`) | < 2 ms | CPU |
| Agio: trascinamento del valore, fino alla scena (`scene/ease_drag`) | < 16 ms | CPU |
| Bundle WASM | < 5 MB compresso | — |
| Avvio a freddo web | < 3 s | — |

Regole: allocatori ad arena per i dati temporanei, nessuna allocazione nel loop di frame, marker Tracy su ogni fase, timestamp query GPU per ogni passata.

## Testing e qualità

Il test che conta è fisico: ogni milestone si chiude con un capo stampato, tagliato in tela e cucito.

- **Test di proprietà** (proptest) sulle operazioni di mesh: invarianti dell'half-edge, caratteristica di Eulero, nessuna faccia degenere dopo i tagli.
- **Test golden**: quattro capi di riferimento (gonna dritta, corpetto con pinces, t-shirt e un abito da sera: corpetto allacciato davanti, collo all'americana con fasce incrociate, volant a cascata sul fianco, gonna a tubino con allacciature laterali) con risultati attesi e tolleranze. Le cuciture corrispondenti devono differire meno di 1 mm.
- **Prova in tela**: il cartamodello stampato viene tagliato in tela grezza e cucito, poi confrontato con il 3D. Va fatta con un modellista o una sarta.
- **Regressione visiva**: render wgpu headless confrontati con immagini di riferimento.
- **Fuzzing** del caricamento file con cargo-fuzz.
- **CI**: build Linux, Windows, macOS e WASM a ogni push; clippy pedantic; benchmark con soglia di regressione del 10%.

## Roadmap

Sette milestone per arrivare a un prodotto usabile; la M2 è il primo traguardo che conta, perché lì si taglia un capo vero. Le durate presuppongono che il collo di bottiglia siano i test e le prove in tela: sono stime, non impegni.

| Milestone | Contenuto | Criterio di completamento | Durata stimata |
| --- | --- | --- | --- |
| M0 Fondamenta | Workspace, CI, wgpu su web e desktop, bus di comandi, benchmark, Tracy | Build verde su tutte le piattaforme; un triangolo renderizzato nel browser del telefono | 1 settimana |
| M1 Avatar e linee | Corpo base, morph per misure, BVH, tratti geodetici e spline, snap, undo | Una linea princesse tracciata in meno di 30 s su tablet; le linee seguono il corpo quando cambiano le misure | 2 settimane |
| M2 Pezzi e cartamodello | Taglio, pezzi, LSCM + ARAP, cuciture, margini, PDF A4/A0 | Gonna e corpetto stampati, tagliati in tela e cuciti che chiudono; errore sulle cuciture < 2 mm | 3 settimane |
| M3 Volume | Agio, svasatura, arricciatura, volant a cascata, simmetria, pince automatiche | Gonna a ruota e manica a sbuffo realizzate in tela; cartamodello completo dell'abito di riferimento | 2 settimane |
| M4 Simulazione | Triangolazione, XPBD su GPU, cucitura virtuale, collisione con l'avatar, preset tessuti, render zero-copy | Abito drappeggiato sull'avatar in meno di 5 s; 60 fps su GPU integrata | 3–4 settimane |
| M5 Prodotto | Formato .mou, grading v1, vista 2D curata, desktop Tauri, onboarding | Una persona che non è modellista crea e stampa un capo da zero in meno di un'ora | 3 settimane |
| M6 AI | Descrizione testuale → linee sul corpo, relative ai riferimenti, con Claude API | Da "abito monospalla con gonna a ruota" a linee modificabili in meno di 30 s | 2 settimane |

Totale stimato: 16–17 settimane alla M6. Dopo inizia la fase "verso CLO" (sezione successiva).

## Cosa serve per competere con CLO3D

Dopo la M6 il prodotto è utile, ma per competere con CLO servono soprattutto dati e strumenti industriali, non più velocità.

- **Fisica dei tessuti misurata**: un kit di misura e una libreria di tessuti reali. È il vantaggio più difficile da copiare.
- **Più strati e autocollisione robusta**: fodere, giacca sopra camicia, colletti con interfodera.
- **Grading multi-taglia** e formati industriali (DXF-AAMA/ASTM in import ed export), compatibili con Gerber, Lectra e Optitex.
- **Accessori**: bottoni, cerniere, elastici, impunture, pieghe, nervature.
- **Rendering fotorealistico**: path tracer e video a 360°; avatar animati per la passerella.
- **Collaborazione**: cloud, commenti, versioni, condivisione con i fornitori (l'equivalente di CLO-SET).
- **CAD 2D completo**: CLO ha strumenti di modellistica 2D molto maturi; noi partiamo dal 3D e dovremo recuperare.

Dove possiamo vincere: progettazione partendo dal 3D (moulage), linee generate da testo con l'AI, open source, funziona nel browser, prezzo. Un modello sostenibile: core open source, servizi cloud e collaborazione a pagamento.

## Rischi e mitigazioni

Il rischio principale non è tecnico: è inseguire le funzioni di CLO prima che il cartamodello funzioni davvero.

| Rischio | Impatto | Mitigazione |
| --- | --- | --- |
| Volumi non sviluppabili: cartamodelli che non chiudono | Alto | ARAP, pince automatiche, prova in tela a ogni milestone |
| Inseguire la parità di funzioni con CLO | Alto | I criteri delle milestone sono capi cuciti, non elenchi di funzioni |
| Poco tempo per i test fisici | Alto | Una prova in tela a settimana; coinvolgere presto un modellista |
| Autocollisione e più strati instabili | Alto (per il livello CLO) | Solo collisione con l'avatar fino alla M5; autocollisione dopo, con collisione continua |
| Supporto WebGPU variabile (browser mobili, webview) | Medio | Rilevamento all'avvio, messaggio chiaro, build desktop |
| Integrazione wgpu nativo + Tauri | Medio | Desktop v1 con WebGPU nella webview; nativo solo quando serve |
| Licenza dell'avatar | Basso | MakeHuman con licenza libera, niente SMPL |

## Prossimi passi

Per partire con la M0 servono quattro decisioni e un repository.

- [ ] Scegliere nome del progetto e licenza (MIT/Apache-2.0 oppure AGPL)
- [ ] Creare il repository GitHub e impostare workspace, CI e il primo render wgpu
- [ ] Configurare un sottodominio con header COOP/COEP per la build web
- [ ] Confermare i capi di test (proposta: gonna dritta, corpetto con pinces, t-shirt, abito da sera di riferimento)
- [ ] Procurare tela grezza e trovare un modellista o una sarta per le prove
