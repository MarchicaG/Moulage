# M8-T04: "ci si entra?", fatto il 2026-12-23

> *Original design notes, in Italian. Roles named here (`architetto`, `geometra`, `core`, `sviluppatore`, `revisore`) are the roles of whoever did each task; some notes mention working files (progress log, reviews) that are not part of this repository. The current state is in `docs/STATUS.md`.*

Codice in `crates/mou-core/src/scene/entry.rs` (regole nel commento in testa), decisione D167.

- **Verifiche:** `tests/entry_golden.rs` (13 capi × 9 taglie contro la tabella a mano), `entry_rules.rs` (polso, caviglia, piega dietro, monospalla, rimedio, Jersey, silenzi, proptest di monotonia), `entry_no_alloc.rs`, benchmark `scene/entry_check` e `scene/entry_worn`.
- **Tabella cambiata:** gonne dritte dalla testa, «sì»; il conto a mano dei fianchi delle ruote parte dalla vita e non dalla linea tracciata, come misura il cartamodello; il bordo della monospalla non è più un conto.
- **Ventaglio:** interpolato, meno dell'1% dal cartamodello aperto.
