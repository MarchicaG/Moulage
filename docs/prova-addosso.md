# Prova del capo addosso

> *A guide for trying the app or sewing a toile, in Italian; not yet translated. It may refer to builds and PDFs under `out/`, which you make yourself (see the README).*

Questa prova serve a vedere se il capo, messo "addosso" al manichino come tessuto vero,
cade in modo credibile e se il cartamodello che ne esce ha senso. Non serve conoscere il progetto.

## Come aprire l'app

- Con la build pronta: apri `out/prove/M4/Moulage.app` (clic destro, "Apri", la prima volta).
- Oppure dal Terminale, nella cartella del progetto:
  1. `npm --prefix apps/web ci` (una volta sola)
  2. `npm --prefix apps/web run build`
  3. `npm --prefix apps/web run preview`
  4. Apri in Chrome l'indirizzo `http://localhost:4173`.

Serve un Mac con una scheda grafica recente. Se compare "WebGPU non disponibile", il browser non è adatto:
usa Chrome aggiornato.

## Cosa fare

1. In alto, alla voce "Esempi", scegli "Abito" (poi provane altri: "Gonna a ruota", "Corpetto con manica").
2. Premi il bottone "Addosso" (resta nel riquadro, vicino alle taglie).
3. Guarda le parole accanto al bottone: "si prepara", poi "cade", poi "fermo". Il capo si posa sul manichino.
   La caduta va a velocità doppia del vero e dura circa 4 secondi sul portatile (di più con gonne larghe e taglie grandi):
   aspetta la scritta "fermo".
4. Gira intorno al manichino col dito o col mouse: il capo sta sopra le spalle e i fianchi, senza buchi sul corpo?
5. Sotto compaiono i tessuti: Tela, Jeans, Seta, Jersey, Lana. Toccane uno: il capo si riassesta.
   La seta cade morbida e il jeans resta rigido: ti sembra giusto?
6. Cambia taglia nel pannello "Corpo": il capo cade di nuovo sul corpo nuovo.
7. Premi "Rimetti addosso": il capo cade di nuovo da capo. Usalo se il capo si ferma in una posizione strana.
8. "Annulla" riporta il tessuto o la taglia di prima. Poi spegni "Addosso": torna il manichino da solo.

## Cosa aspettarti

- Se una cucitura del cartamodello resta aperta, o una linea è troppo vicina a un'altra, "Addosso"
  non parte e sotto il bottone una frase dice perché e cosa spostare. È voluto: un capo che non si cuce
  non va provato addosso.
- Se il computer non ce la fa, la frase dice che il dispositivo non regge il capo addosso. Il resto
  dell'app funziona uguale (linee, pezzi, cartamodello, stampa): spegni "Addosso" e vai avanti.
- In "Linee" il capo si nasconde, perché serve vedere il corpo.

## Difetti già noti (non servono nel rapporto)

- L'abito monospalla alle taglie 38 e 42 dice "cade" per circa 11 secondi, poi si ferma.
- Se in "Linee" una linea ha sotto di sé una frangia di trattini, vuol dire che lì il capo scende ancora:
  il cartamodello allunga quell'orlo, ma sul corpo la linea resta dov'è.
- Un capo molto grande, oltre i limiti del computer, ha la sua frase: "Questo capo è troppo grande per vederlo addosso:
  accorcialo o stringilo". Rimpicciolisci il capo e riprova: non serve ricaricare la pagina.
- Il capo appeso è un po' più lungo del cartamodello: la tela, pesando, si allunga fino al 2% (circa 1 cm su una gonna
  lunga 60 cm). Non è un errore: tienine conto quando giudichi la lunghezza. Il cartamodello stampato non cambia.

## Cosa riportare

Scrivi, anche in poche parole:

1. Quale esempio e quale tessuto hai provato, e a che taglia.
2. Se il capo cade e si ferma, e quanto ci mette (a occhio).
3. Se ti sembra giusto: lunghezza, larghezza, come cade. Dove no, con una schermata se puoi.
4. Se compare una frase che non capisci, copiala così com'è.
5. Se ricompare un riquadro rosso "Errore della GPU", premi "Ricarica" e dimmi cosa stavi facendo.
