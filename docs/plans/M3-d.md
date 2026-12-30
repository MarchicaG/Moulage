# M3 — Tappa D: agio e manica (piano aggiornato dopo la tappa C, 2026-11-22)

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Sostituisce T30–T36 e le righe D1–D3 di `docs/plans/M3.md` (2.5, 2.6, sezioni 7–9). Il resto di quel piano vale.

Note dell'architetto alla consegna: T30 non rigenera i golden esistenti (a agio 0 l'uscita è l'ingresso al bit), quindi la rigenerazione unica la fa la coda geometrica in D1; la causa di m3 **non è verificata** (`hem.rs:637` interpola già l'angolo e sposta di `mm` lungo una direzione unitaria: T30c parte da un test rosso che trova la causa); gli spostamenti di `gonna` e `gonna-piega` sono una stima, non una misura.

## 1. Obiettivo e criterio
Corpetto a specchio con agio 10 mm e manica corta a sbuffo, dal corpo al PDF alle tre taglie, cucibile: colmo cucito = giro e sotto braccio uguale sui due lati entro 1 mm, nessun `Flipped`. In più i cartamodelli esistenti escono con orlo parallelo e bordo liscio, rigenerati una volta sola.

## 2. Cosa cambia rispetto a `M3.md` (decisioni dell'architetto, reversibili, da copiare in `DECISIONS.md`)
- **Agio = misura di vestibilità** (T28, R3 scattato). Niente "Più agio" sulle note `Snug`/`Tight`, nessun testo che lo prometta come rimedio. Superficie: scostamento trattenuto (alzata = min(agio, 0,8 × raggio della sfera vuota), pendenza ≤ 0,25).
- **Criterio di T30 riscritto.** `folded_mm2` = 0 fino a 5 mm alle nove taglie; ≤ 100 mm² a 10 e ≤ 180 a 20, tutto entro 80 mm da sotto-ascella e cavallo, fissato in un test con i numeri. Un solo tentativo di portare a 0 i 10 mm (è il valore dei golden); se non riesce resta dichiarato. Ciò che conta lo prova T34: i pezzi dei capi a 10 e 20 mm si stendono senza `Flipped`.
- **Campo 0–20 mm per ora.** "Ampia 35" entra solo se T30 misura a 35 mm pieghe ≤ 180 mm² e T34 non trova `Flipped`; altrimenti tre pastiglie e cursore a 20.
- **Il raggio della sfera vuota dipende dalla forma, non dall'agio**: si calcola al cambio di forma o taglia (`EaseField`), non a ogni frame del cursore. Così `body/ease` (0,5 ms) è la sola applicazione.
- **Orlo (m3): vincono le cuciture.** I fianchi restano più lunghi esattamente di `mm` nella loro direzione (è ciò che fa cucire). L'orlo nuovo sta a `mm` dalla linea d'orlo ovunque, salvo un raccordo dichiarato entro 30 mm dai fianchi dove fianco e orlo non sono in squadra. Firma di `drop_hem` invariata: `scene/pattern.rs` non si tocca per l'orlo.
- **T34 cambia contenuto.** T13b ha già tolto lo spigolo del colmo: T34 diventa "manica con agio e manica aperta", test prima e correzioni solo se rossi.
- **m6 non aspetta T30**: a agio 0 la superficie è identica al bit, quindi T30 non rigenera i golden esistenti. m6, m2 e orlo vanno insieme in D1 con una sola rigenerazione (T30d).

## 3. Task
| Task | Cosa fa | File | Dip. | Si chiude quando |
| --- | --- | --- | --- | --- |
| **T30** Superficie con agio | `EaseField::rebuild(&BodyAsset, surface, ws)` e `apply_ease(&EaseField, surface, mm, out) -> EaseStats { max_mm, folded_mm2 }`; la candidata 1b di `ease_probe.rs` portata in produzione | `mou-mesh/src/body/{ease.rs,mod.rs}`, `tests/body_ease.rs`, bench | T28 | A 0 identico al bit; simmetria; criterio di piega della sezione 2; circonferenze 0,87–1,10 × 2π·mm fissate; zero allocazioni; `body/ease` ≤ 0,5 ms; `body/ease_field` misurato (vedi R2) |
| **T30a** Cerniera sugli spigoli corti (m6) | L'asta del bordo salta i vertici sotto 0,084 mm su tutto il bordo, come già accanto alla piega | `mou-pattern/src/flatten/arap.rs`, `flatten_golden.rs` | — | `corpetto`: nessuno spigolo corto oltre 1° (erano 28 oltre 2°, peggiore 3,9°); `flatten_5k` e `_fold` entro budget; `centre_square` verde |
| **T30b** Bordo aperto liscio (m2) | Corde tra i labbri allineate ai tratti che ruotano | `mou-pattern/src/spread.rs`, `spread_golden.rs` | T30a | Svolte alterne ≤ 1° su orlo a mezza ruota e vita arricciata (erano ±9,6° e ±13,9°); lunghezza del bordo entro 0,02%; cuciture invariate; `pattern/spread` ≤ 0,5 ms |
| **T30c** Orlo parallelo (m3) | Prima un test rosso che riproduce 535,3 (44) e 525,8 (54) e trova la causa: `hem.rs:637` interpola già l'angolo, quindi non va data per nota. Poi la correzione in `drop_hem` | `mou-pattern/src/hem.rs`, test nuovo `mou-core/tests/hem_level.rs`, `hem_golden.rs` | T30b | Distanza orlo–linea d'orlo = `mm` ± 0,5 fuori dal raccordo, prima e dopo l'apertura, su `gonna`, `gonna-piega`, `gonna-ruota` alle tre taglie; fianchi +`mm` esatti e uguali entro 0,002; `hem_incremental` e `hem_no_alloc` verdi senza modifiche |
| **T30d** Rigenerazione unica | `expected.json`, numeri di `flatten_golden.rs`, tabella prima/dopo in `M3-note.md`; in `prova-tela.md` l'atteso dell'orlo torna "in piano" | `tests/golden/*/expected.json`, `docs/` | T30a–c | `golden`: 5 capi × 3 taglie, peggiore cucitura ≤ 0,08 mm; note e fogli invariati oppure spiegati riga per riga |
| **T31a** Agio nel documento, protocollo, sequenze | `Document.fit: Fit { ease_mm }` (0–40, `serde(default)`), `Edit::SetEase`, comandi `setEase` e `traceReference`, `AvatarView.{easeMm, easeGainMm}`, `InteractionView.referenceUnderPointer`; nodo dell'agio in `BodyScene` con chiave propria e funzione identità; passi `Ease(mm)` nei proptest incrementali | `mou-core/src/{doc.rs,edit.rs,command.rs,update.rs,scene/body.rs}`; `scene/pattern.rs` solo se la chiave della superficie non copre già l'agio; test `hem_incremental.rs`, `spread_incremental.rs`, `scene_finish.rs`, `file_json.rs`, bindings | — | Incrementale = motore nuovo con `Ease` tra ventagli, orli, taglie, Annulla; un file senza `fit` si carica; tipi TS generati |
| **T31** Agio nella scena | La funzione vera al posto dell'identità: superficie di lavoro = agio(forma); misure e taglie invariate al bit; linee e pezzi seguono come a un cambio di taglia; span `ease` | `mou-core/src/scene/body.rs`, `scene_body.rs`, bench | T30, T31a | `scene/ease_drag` ≤ 16 ms; `scene/body_update` ≤ 2 ms; guadagni sugli anelli in `easeGainMm`; le sequenze di T31a ancora verdi; zero allocazioni |
| **T33** Ricalca un riferimento | Come in `M3.md` (nodi ogni 60 mm, una linea morbida, un solo Annulla, rifiuto se sovrappone) | `mou-core/src/tool/{mod.rs,edit_ops.rs,hit.rs}`, `tool_edit.rs` | T31a | Giro, vita, fianchi, seno ricalcati alle tre taglie; un passo di Annulla |
| **T32** Web: Vestibilità e Ricalca | Pastiglie e cursore (un solo `SetEase` per gesto), guadagni in mm, pastiglia "Ricalca"; nessun pulsante "Più agio" | `apps/web/src/ui/{BodyPanel.tsx,EaseControl.tsx,LinesBar.tsx,strings.ts}`, e2e | T31a (client finto), poi T31, T33 | e2e: cursore, Annulla, ricalco del giro; nessuna logica geometrica nella UI |
| **T34** Manica con agio e manica aperta | `sleeve_probe` diventa test vero: nove taglie × agio 0/10/20; colmo ×1,4 e fondo ×1,6 arricciato (primo test del repository che apre un pezzo cucito con sé stesso). Correzioni solo se rosso, in `ease.rs` o `spread.rs`, mai in `scene/` | `mou-core/tests/sleeve_golden.rs` (nuovo); eventuali correzioni | T31, T30d | Colmo ≤ 15°, nessun `Flipped`, colmo = giro entro 0,05 mm, sotto braccio uguale, PDF stampato in tutti i casi; con colmo e fondo aperti il contorno non incrocia |
| **T35** Capi golden con manica | Ricette, `corpetto-manica`, voci "Corpetto con manica" e "Manica a sbuffo" in Esempi; caso proptest con due aperture sullo stesso pezzo, un cambio di taglia e un `Ease` | ricette, `tests/golden/corpetto-manica/`, `golden_recipes.rs`, `spread_incremental.rs` | T34 | 38/44/54 fino al PDF: colmo cucito = giro e sotto braccio entro 1 mm; `golden` 6 capi × 3 taglie; `wasm-parity` entro 10⁻⁴ mm (non al byte) |
| **T36** Chiusura | Benchmark e baseline (m7 compreso), e2e, build web e desktop, `out/prove/M3-d/`, `PROGRESS.md` | script, `benches/baselines/`, `docs/` | T32, T35 | Tutti i controlli di `CLAUDE.md` verdi |

## 4. Ondate (due autori mai sullo stesso file)
| Ondata | In parallelo | Note |
| --- | --- | --- |
| D1 | T30 (geometra, `mou-mesh`) · T30a → T30b → T30c (un solo geometra, in serie: `flatten/`, `spread.rs`, `hem.rs`) → T30d · T31a (core) | T31a è il solo che può toccare `scene/pattern.rs` nella tappa |
| D2 | T31 (core, `scene/body.rs`) · T33 (core, `tool/`) · T32 (sviluppatore, prima sul client finto) | T31 parte quando T30 è su `main` |
| D3 | T34 (geometra) → T35 (core) → T36; revisione mirata | **Stop: build da provare e PDF** |

## 5. Golden: una sola rigenerazione
- Si muovono in T30d e non più dopo. T30, T31 e T34 non li toccano (agio 0 = identità); `corpetto-manica` nasce in T35 già sul codice corretto.
- **Di quanto.** Orlo a metà telo più lungo di circa 4,7 mm alla 44 e 16 mm alla 54 su `gonna-ruota`. Su `gonna` e `gonna-piega` la stima è sotto 2 mm (ventaglio di base piccolo): T30c la misura. Vertici dei bordi aperti di 0,2–0,27 mm (m2), spigoli corti di qualche micron (m6). Fianchi, vita, tacche e cuciture non si muovono.
- **La prova in tela già consegnata resta valida.** Mezza ruota alla 44: cuciture, tacche, vita, piega e arricciatura non cambiano. Solo la domanda "l'orlo cade in piano?" si legge con l'atteso già in guida ("a metà telo fino a 5 mm più corto"). Non serve ristampare: il PDF nuovo esce con `out/prove/M3-d/`.

## 6. Chiusura della tappa
- Controlli di `CLAUDE.md`; `golden` a 6 capi; budget `body/ease`, `scene/ease_drag`, `scene/body_update`, `pattern/spread`, `flatten_5k*`.
- **Da stampare** in `out/prove/M3-d/`, taglia 44, A4 e A0: corpetto con agio 10 e manica a sbuffo; mezza ruota con orlo parallelo. Riga in "Prove in tela da fare". La guida dice: braccio del manichino a 46°, quindi colmo basso e bicipite largo; agio percepito contro i mm dichiarati; arricciatura del colmo tra le tacche.
- **Revisione mirata** (`revisore`): `body/ease.rs`, `scene/body.rs`, `hem.rs`, `spread.rs` (corde), `flatten/arap.rs`, `tool/`, le sequenze con `Ease`. Domanda esplicita: si cuce la manica?

## 7. Rischi e ripieghi
| Rischio | Ripiego |
| --- | --- |
| R1 La correzione dell'orlo riapre la classe G1/N1 | Firma invariata, test incrementali non modificati; se dopo tre tentativi non regge: `drop_hem` com'era, m3 dichiarato in guida, T30d rigenera solo per m2 e m6 |
| R2 `EaseField` troppo lento durante un trascinamento di taglia (circa 16 ricerche BVH per vertice nelle pieghe) | Campo rifatto alla chiusura del gesto, durante il gesto vale quello vecchio (dichiarato); mai sforare `scene/body_update` |
| R3 Le pieghe residue cadono sotto il colmo e la manica piega a 10 o 20 mm | T34 lo misura; ripieghi in ordine: alzata più trattenuta entro 80 mm dall'ascella; golden a 5 mm; manica senza agio dichiarata |
| R4 Colmo e fondo aperti insieme incrociano il contorno | Rifiuto tipizzato già presente; il golden tiene solo il colmo aperto |
| R5 Fianchi esatti e orlo parallelo incompatibili su fianchi molto svasati | Vincono i fianchi; raccordo di 30 mm fissato in un test con il suo numero |

## 8. Cosa tagliare, in ordine, se la tappa si allunga
1. "Ricalca" (T33 e la sua metà di T32): gli Esempi portano già il giro. 2. "Ampia 35": campo a 20 mm. 3. Fondo arricciato della manica: resta lo sbuffo al colmo. 4. m2 dichiarato invece che corretto, per tutta la M3 (non rimandato: rigenererebbe due volte).
**Non si tagliano:** T30c (o il suo ripiego dichiarato), T34, le sequenze di T31a, il criterio di cucitura di T35.

## 9. Decisioni dell'utente
Nessuna: tutto ciò che è deciso qui è reversibile senza cambiare il formato (`fit` è `serde(default)`). Da riferirgli senza fermarsi: la prova in tela consegnata resta valida; la manica nasce su un braccio alzato di 46° (limite della posa, già aperto).
