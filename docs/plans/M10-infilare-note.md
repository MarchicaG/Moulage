# Nota: nessun tocco chiude fuori chi indossa (seguito di D224)

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Testo per `docs/DECISIONS.md`.

- **Bottoni.** Prima del tocco il core prova il capo con i bottoni (`PatternScene::losses`, `Tried::shut_out`):
  se non si infila più, la pastiglia è spenta e dice dove mettere prima una cerniera (`ButtonsShut`). `tuta`:
  rifiutati alle nove taglie, sui due centri; davanti entrano dopo la cerniera dietro.
- **Cerniera nuova.** Non è mai il punto più stretto. È lunga quanto chiesto (200 mm) se si entra con agio;
  altrimenti è la più corta oltre la quale non si guadagna più spazio (entro 5 mm), più un passo di 10 mm. Una
  gonna si giudica dai piedi anche se passa appena dalla testa. 180 cerniere sui golden, toccate a 38, 44 e 54 e
  indossate alle nove taglie: nessuna chiude fuori.
- **Polsino.** Toglie la sua altezza prima dall'allungamento della manica, poi dalla linea. Se non tiene, il
  tocco è rifiutato e non cambia niente. Limite: se non resta allungamento, il file non dice da dove veniva
  l'altezza; tolto dopo una riapertura, il polsino abbassa la linea invece dell'allungamento, alla stessa fine.
- **Controllo «si infila?».** Il limite di un'apertura vicino ai suoi cardini è il giro del pezzo per la
  distanza, non tutto il guadagno: meno silenzi (`Silence::Unsure`).
- **Corpetti allungati (D220).** All'apertura un avviso, una volta per browser (`Event::HemsWidened`): il file
  non dice se è stato salvato prima, quindi lo riceve anche chi ha disegnato il corpetto dopo.
- **Le parole (31 dicembre).** Un abito che si apre dallo scollo fin dove passano i fianchi si infila **dai piedi**
  (`EntryWork::neck_opens`): prima diceva «dalla testa», che era vero ma non è come lo si mette. Chi passa giusto dice
  che si infila e che la misura è quella del capo aperto (`EntryView::opened`). Una cerniera rifiutata dice che
  prenderebbe il posto dell'apertura che c'è: «adesso si apre» sembrava un cambiamento. Le frasi di tutti i capi di
  riferimento sono in `crates/mou-core/tests/entry_words.rs`; nessun verdetto è cambiato.
