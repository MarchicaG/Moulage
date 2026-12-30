# Prova sul tablet

> *A guide for trying the app or sewing a toile, in Italian; not yet translated. It may refer to builds and PDFs under `out/`, which you make yourself (see the README).*

Questa prova serve a capire se tracciare una linea sul manichino funziona bene sul tuo tablet,
con le dita e con la penna. Vale anche come prova della M0 sul telefono: se la fai sul telefono
invece che sul tablet, i passi sono gli stessi. Non serve conoscere il progetto.

## Cosa serve

- Il Mac con il progetto già scaricato.
- Un tablet con un browser adatto:
  - iPad: iPadOS 26 o successivo, con Safari.
  - Android: Chrome recente e aggiornato.
  - Altri browser: non verificati.
- Una penna, se ce l'hai (non è obbligatoria: scrivi "no" nel rapporto).
- Mac e tablet sulla stessa rete Wi-Fi (per la strada 1).
- Un cronometro (quello del telefono va bene).

La grafica del browser (WebGPU) funziona solo su `https://` o su `localhost`:
un semplice `http://` con l'indirizzo del Mac non basta.

## Preparazione sul Mac (una volta sola)

1. Apri il Terminale nella cartella del progetto.
2. Prepara l'app: `npm --prefix apps/web ci`
3. Costruiscila: `npm --prefix apps/web run build`
4. Aspetta la fine, senza errori rossi.

## Strada 1: rete locale con certificato autofirmato

1. Sul Mac lancia: `npm --prefix apps/web run preview:lan`
2. Nel Terminale compaiono righe `Network:` con indirizzi come `https://192.168.1.20:4173/`.
   Scegli quello della tua rete Wi-Fi (di solito inizia con `192.168.` o `10.`).
   Ignora quelli di VPN.
3. Sul tablet apri il browser e scrivi quell'indirizzo, compreso `https://`.
4. Il browser mostra un avviso: "La connessione non è privata" (o simile).
   È normale: il certificato lo abbiamo creato noi.
5. Accettalo:
   - Safari: "Mostra dettagli", poi "visita questo sito web", poi conferma.
   - Chrome: "Avanzate", poi "Procedi su ... (non sicuro)".
6. Aspetta qualche secondo.
7. Quando funziona vedi il manichino grigio su fondo scuro, con la barra in alto (Corpo, Linee, Annulla, Ripeti, Davanti, Dietro, Sinistra, Destra) e il pannello "Corpo" con le taglie.

Se invece vedi:
- Pagina che non si apre: Mac e tablet non sono sulla stessa rete, oppure il firewall del Mac
  blocca la connessione. Controlla l'indirizzo e riprova.
- Una pagina con il titolo "WebGPU non disponibile" e una frase sotto: il browser non ammette WebGPU
  con questo certificato, o il tablet non è adatto. Passa alla strada 2 (Android) o 3.
- Un riquadro rosso con il titolo "Errore della GPU" e il pulsante "Ricarica": la scheda grafica si è
  fermata (succede, per esempio, se la scheda del browser resta in secondo piano). Premi "Ricarica".
  Se ricompare di continuo, riportalo (vedi sotto).
- Una pagina con il titolo "Errore": l'app non è partita. Riporta il testo (vedi sotto).

Quando hai finito, torna al Terminale del Mac e premi `Ctrl+C` per fermare il programma.

## Strada 2: solo Android, cavo USB

Qui il tablet vede l'app come `localhost`, che il browser considera sicuro.

1. Sul tablet attiva le "Opzioni sviluppatore" e il "Debug USB".
2. Collega il tablet al Mac con il cavo e consenti il debug quando lo chiede.
3. Sul Mac lancia: `npm --prefix apps/web run preview`
4. Sul Mac apri Chrome e vai a `chrome://inspect/#devices`.
5. Premi "Port forwarding", inserisci porta `4173` e indirizzo `localhost:4173`, spunta "Enable port forwarding", poi "Done".
6. Sul tablet apri Chrome e vai a `http://localhost:4173`.
7. Guarda se compare il manichino, come nel punto 7 della strada 1.
8. A fine prova premi `Ctrl+C` nel Terminale.

## Strada 3: indirizzo HTTPS temporaneo (tunnel)

Usala se le prime due non bastano. Serve un servizio di tunnel che installi tu
(per esempio `cloudflared`). Il piano prevede anche, in alternativa, un sottodominio
su un server del progetto.

1. Sul Mac lancia: `npm --prefix apps/web run preview`
2. In un secondo Terminale lancia, per esempio: `cloudflared tunnel --url http://localhost:4173`
3. Il programma stampa un indirizzo `https://....trycloudflare.com`.
4. Aprilo sul tablet. Qui non c'è nessun avviso, il certificato è valido.
5. Se la pagina dice "Blocked request" (host non ammesso), rilancia il passo 1 con `MOU_ALLOWED_HOSTS=nome.del.tuo.host` (più host separati da virgola); `*.trycloudflare.com` è già ammesso.
6. A fine prova ferma entrambi i programmi con `Ctrl+C`.
   Il tunnel rende l'app visibile a chiunque abbia l'indirizzo: non lasciarlo acceso.

## Cosa fare (con il cronometro)

Per vedere i tempi di disegno aggiungi `?dev=1` in fondo all'indirizzo (per esempio
`https://192.168.1.20:4173/?dev=1`): sotto la barra compare la casella "Tempi di disegno": spuntala.

### 1. Tracciare la princesse (cronometra)

La princesse è una linea che va dalla spalla alla vita, passando sul seno.

1. Premi "Linee" nella barra in alto. Il tasto "Linee" diventa blu e in basso, sopra la striscia "Ruota", compare "Trascina sul corpo per tracciare una linea".
2. Premi "Davanti" per guardare il manichino da davanti.
3. Fai partire il cronometro. Appoggia il dito (o la penna) sulla spalla e trascina fino alla linea della vita:
   mentre trascini l'anteprima segue il dito, e vicino alla spalla e alla vita compare un'etichetta
   (per esempio "Spalla sinistra" o "Linea della vita") quando la linea si aggancia.
4. Solleva il dito. La linea resta selezionata (arancione, con un cerchietto a ogni punto) e in basso compare una barretta con "Morbida" e "Tesa", la lunghezza (per esempio `53,0 cm`) e "Elimina".
5. Per piegarla sul seno: tocca la linea, poi trascina il punto in mezzo fino alla punta del seno
   (si sposta solo la linea che hai toccato: trascinando da un'altra ne tracci una nuova)
   (l'etichetta può dire "Punta del seno sinistro"; le linee azzurre sul corpo sono le linee di riferimento).
6. Ferma il cronometro. Scrivi il tempo.

Altre prove facoltative: tocca un punto e trascinalo per spostarlo; trascinalo sopra un altro punto per unirli;
seleziona una linea o un punto e premi "Elimina" o "Elimina punto" nella barretta in basso;
prova "Tesa" al posto di "Morbida".

### 2. Cambiare taglia

1. Premi "Corpo" nella barra in alto: compare il pannello "Corpo" con le taglie da 38 a 54.
2. Premi 38, poi 54, poi di nuovo 42. Dopo ogni cambio guarda dove si trova la linea:
   deve restare sulla spalla, sul seno e sulla vita, e diventare più lunga con le taglie grandi.
3. Premi "Linee" per rivedere la linea.

### 3. Annulla e ripeti

1. Premi "Annulla" più volte: i passi spariscono uno per uno, dall'ultimo al primo: prima i tre cambi di taglia, poi la piega, poi la linea.
2. Premi "Ripeti" per riportarli.

### 4. Girare, spostare, ingrandire il corpo

Provalo sia con le dita sia con la penna (se c'è):

- Girare: in modalità "Linee" trascina con un dito partendo dallo sfondo (fuori dal corpo),
  oppure trascina sulla striscia "Ruota" in fondo allo schermo.
  Dopo che la penna è stata usata una volta, un dito solo gira sempre il corpo.
- Spostare e ingrandire: due dita; muovile insieme per spostare, avvicinale o allontanale per ingrandire.
- I pulsanti "Davanti", "Dietro", "Sinistra", "Destra" portano subito alla vista scelta.

## Cosa guardare

- Le linee di riferimento azzurre (seno, vita, fianchi, spalla, giromanica) sono dove ti aspetti sul corpo?
- Alle taglie estreme (38 e 54) il corpo ha un aspetto sensato, senza deformazioni strane?
- È fluido: nessuno scatto mentre trascini o giri? Con `?dev=1` e "Tempi di disegno" acceso
  riporta i numeri che vedi (CPU, e i tempi GPU se compaiono).
- Nessun riquadro rosso "Errore della GPU" e nessuna pagina "WebGPU non disponibile".

## Cosa riportare

Copia questo elenco e riempilo:

```
Tempo della princesse (secondi):
Dispositivo (modello e versione iPadOS/Android):
Browser e versione:
Strada usata (1, 2 o 3):
Penna (sì/no):
Gesti scomodi o che non rispondono:
Linee di riferimento fuori posto (quali, a che taglia):
Fluidità (scatti? numeri di "Tempi di disegno"):
Messaggi di errore (titolo e testo esatti, meglio con uno screenshot):
```

Se qualcosa non parte, il rapporto vale lo stesso: scrivi cosa vedi.
