# Prova del primo capo

> *A guide for trying the app or sewing a toile, in Italian; not yet translated. It may refer to builds and PDFs under `out/`, which you make yourself (see the README).*

Questa prova serve a capire se una persona che non sa disegnare né fare modellistica riesce, solo
con la guida del programma, ad arrivare dal manichino al PDF di una gonna. Non serve conoscere il
progetto. Non aiutare chi fa la prova: se si blocca, quello è il risultato.

## Cosa serve

- Il Mac con il progetto già scaricato.
- Un cronometro (quello del telefono va bene).
- Carta e penna, o un file, per gli appunti.

## Preparazione (una volta sola)

Scegli una strada.

**Strada A: il programma del Mac.** Apri `out/prove/M5-a/Moulage.app` (se il Mac dice che non si
può aprire, tieni premuto Ctrl, clicca sull'icona e scegli "Apri").

**Strada B: nel browser.**
1. Apri il Terminale nella cartella del progetto.
2. Lancia: `npm --prefix apps/web ci` e poi `npm --prefix apps/web run build`.
3. Lancia: `npm --prefix apps/web run preview`.
4. Apri in Chrome o Safari l'indirizzo `http://localhost:4173` in una **finestra privata**
   (Safari: File, Nuova finestra privata; Chrome: Nuova finestra di navigazione in incognito).

## Partire da un programma mai aperto

La guida compare solo la prima volta. Se il programma era già stato usato, azzera la memoria:

- Browser: usa sempre una finestra privata nuova (chiusa la finestra, la memoria sparisce).
- Moulage.app: chiudila, poi nel Terminale lancia
  `rm -rf ~/Library/WebKit/dev.moulage.desktop ~/Library/Caches/dev.moulage.desktop`
  e riaprila. (Cancella solo i dati di questo programma: i tuoi lavori salvati in Moulage.)

Quando parte devi vedere il manichino con sotto tre pastiglie: "Una gonna, ti guido",
"Parto da un esempio", "Faccio da me". Se non ci sono, la memoria non era vuota: ripeti l'azzeramento.

## La prova (con il cronometro)

1. Fai partire il cronometro.
2. Tocca "Una gonna, ti guido".
3. Da qui segui solo la striscia blu in alto, che dice un passo alla volta ("3 di 9 · ..."). Non
   leggere altro, non chiedere aiuto, non guardare questa pagina.
4. Quando la striscia dice "Hai fatto la tua prima gonna in ... minuti" e il PDF è scaricato,
   ferma il cronometro.

Il programma conta da solo il tempo dal primo avvio al primo PDF e lo tiene solo sul tuo computer;
non lo manda da nessuna parte. Il tuo cronometro serve a confrontarlo.

## Cosa annotare

- Il tempo totale (il tuo cronometro e quello che dice la striscia).
- Dove ti sei fermato più di mezzo minuto, e il numero del passo ("5 di 9").
- Quale frase non hai capito, o hai capito male: scrivila com'è.
- Dove hai toccato sul corpo e non è successo niente.
- Se hai dovuto cercare un pulsante che la frase nominava.
- Se hai chiuso la guida (la X a destra) e perché.
- Alla fine: il PDF si è scaricato? Aprilo: ha le pagine con il quadrato di prova e le lettere?

Non serve stampare né cucire per questa prova: quella è la prova in tela, un'altra volta.

## Se qualcosa non va

- La striscia sparisce: riaprila da "Esempi", voce "Guidami".
- Ti sei perso: "Annulla" in alto riporta indietro di un passo, e la striscia torna al passo giusto.
- Una pagina con "WebGPU non disponibile" o "Errore": riporta il testo così com'è.
