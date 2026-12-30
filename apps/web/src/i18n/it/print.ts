import type { FoldProblem, NotPrintable, SizesRefusal } from '../../generated';
import { listOf } from '../list';

/** Why the print stops; `p` is the name of the piece, where there is one. */
const refusal: Record<Exclude<NotPrintable['type'], 'notOnFold'>, (p: string) => string> = {
  noPieces: () => 'Non c’è ancora nessun pezzo: crea un pezzo in Pezzi.',
  /** The fallback: `suspendedNotDisk` and `suspendedNotWearable` say more, from the status of the piece. */
  suspended: (p) => `${p} non si può stampare: cambia le sue linee prima di stampare.`,
  flipped: (p) => `${p} si ripiega. In Linee, traccia una pince da dentro il pezzo a un bordo, o una linea che lo divide.`,
  overlap: (p) => `${p} ha due parti una sull’altra: sposta una pince o dividi il pezzo con una linea prima di stampare.`,
  notFlattened: (p) => `${p} non si riesce a stendere: cambia le sue linee e riprova.`,
  cutCrossing: (p) => `Il contorno di ${p} si incrocia: allontana i margini o cambia le linee.`,
  cutPinched: (p) => `Due margini di ${p} si toccano in un punto: riduci un margine.`,
  tooLarge: (p) => `${p} non entra in un foglio A0: scegli A4 da unire.`,
  tooManyPages: () => 'Servirebbero troppi fogli: scegli A0 o riduci il capo.',
  hemRefused: (p) => `L’orlo allungato non entra in ${p}: accorcialo trascinando la maniglia, o allarga il pezzo, prima di stampare.`,
  spreadRefused: (p) => `L’apertura non entra in ${p}: richiudi un po’ il bordo trascinando la maniglia, o fai doppio tocco sulla maniglia per tornare a ×1, prima di stampare.`,
};

/** Why a size does not go on the sheets with the others; `n` is the size, `why` the sentence of its print. */
const nestedRefusal: Record<Exclude<SizesRefusal['type'], 'structure'>, (n: number, why: string) => string> = {
  unknownSize: (n) => `La ${n} non è una delle taglie della tabella.`,
  blocked: (n, why) => `La ${n} non si può stampare: ${why}`,
  warning: (n, why) => `La ${n} ha un avviso: ${why}`,
  paper: (_, why) => why,
};

/** The print bar. */
export const print = {
  open: 'Stampa',
  close: 'Chiudi',
  region: 'Stampa del cartamodello',
  paper: 'Carta',
  a4: 'A4 da unire a casa',
  a0: 'A0 in copisteria',
  a4Explain: 'Stampi a casa su A4 e unisci i fogli seguendo lettere e segni.',
  a0Explain: 'Fogli grandi da far stampare in copisteria: niente da unire.',
  sheets: (n: number) => (n === 0 ? 'Nessun foglio da stampare.' : n === 1 ? 'Serve 1 foglio.' : `Servono ${n} fogli.`),
  /** After the sheets to tape together, on A4: all the pages of the PDF, `null` until they are counted. Short: it stays on their line on a phone. */
  a4Cover: (all: number | null) => (all === null ? 'Più le istruzioni.' : `Con le istruzioni, ${all} pagine.`),
  /** The cover and the instructions of an A0 print are pages of A4 (D196): not for the copy shop. */
  a0Cover: (n: number | null, all: number) =>
    n === null
      ? 'Le istruzioni sono nello stesso PDF, in pagine A4: stampale a casa. In copisteria porta solo i fogli A0.'
      : `Le istruzioni sono nello stesso PDF, in ${n} ${n === 1 ? 'pagina' : 'pagine'} A4: ${n === 1 ? 'stampala' : 'stampale'} a casa. In copisteria porta solo i fogli A0. ${all} pagine in tutto.`,
  name: 'Nome del capo (facoltativo)',
  namePlaceholder: 'Nome capo',
  download: 'Scarica il PDF',
  downloadAnyway: 'Scarica comunque',
  downloadConfirm: 'Scarica comunque: tocca ancora',
  confirm: 'Ci sono ancora avvisi aperti, qui sopra. Se vuoi stampare lo stesso, tocca ancora il pulsante.',
  warningsTitle: 'Prima di stampare',
  notesTitle: 'Da sapere',
  /** The end of a download with `n` warnings still open, in short in `list`. */
  savedWith: (n: number, list: string) =>
    `PDF scaricato con ${n} ${n === 1 ? 'avviso' : 'avvisi'}: ${list}. Stampa al 100%, senza adattare alla pagina, e misura il quadrato di prova.`,
  ready: (pages: number) => `PDF pronto: ${pages === 1 ? '1 pagina' : `${pages} pagine`}. Stampa al 100%, senza adattare alla pagina, e misura il quadrato di prova.`,
  saved: (path: string) => `Salvato in ${path}`,
  refusal,
  suspendedNotDisk: (p: string) =>
    `${p} non si può stendere in un pezzo solo: aggiungi una linea che lo apra (da un bordo all’altro, o dal bordo alla zona interna) prima di stampare.`,
  suspendedNotWearable: (p: string) => `${p} comprende parti che non si vestono, come la testa: restringi il pezzo con altre linee prima di stampare.`,
  /** A piece that cannot be cut on the fold stops the print: which, and what to do. */
  foldRefusal: {
    twoFolds: (p) => `${p} tocca il centro davanti e il centro dietro: non può stare sulla piega da tutti e due i lati. Scegli Cucitura o Aperto per uno dei due, poi stampa.`,
    bent: (p) => `Il centro di ${p} non è dritto (succede sotto il cavallo o con una pince): non si può tagliare sulla piega. Scegli Cucitura per il suo centro, poi stampa.`,
    across: (p) => `${p} passa oltre il centro: sulla piega il pezzo coprirebbe la sua altra metà. Scegli Cucitura per il centro o sposta la linea che lo supera, poi stampa.`,
  } satisfies Record<FoldProblem, (p: string) => string>,
  /** Several sizes on the same sheets (D115). */
  nested: {
    title: 'Altre taglie sullo stesso foglio',
    help: 'Ogni taglia ha la sua linea: la più grande è continua, le altre tratteggiate.',
    /** In place of the sizes, with the measures changed by hand. */
    ownMeasures: 'Per stampare più taglie insieme scegli prima una taglia in Corpo: questo corpo ha misure sue.',
    sheetsLater: 'I fogli si contano quando le taglie sono verificate.',
    waiting: 'Aspetto la verifica delle taglie…',
    refusal: nestedRefusal,
    /** The pieces at `n` are not those at `other`: the piece concerned, if it is one, and the sizes that go with `n`. */
    structure: (n: number, other: number, piece: string | null, goes: readonly number[]): string => {
      const why =
        piece === null
          ? `Alla ${n} i pezzi non sono gli stessi della ${other}: di solito una linea ne raggiunge un’altra a una taglia e si ferma prima all’altra.`
          : `Alla ${n} i bordi di ${piece} non sono gli stessi della ${other}.`;
      const what = goes.length === 0 ? `Stampa la ${n} da sola.` : `Con la ${n} puoi stampare ${listOf(goes.map((g) => `la ${g}`), 'e')}.`;
      return `${why} ${what}`;
    },
  },
  /** `p` is a piece, `l` the letter of a seam, `pct` a whole percent, `mm` millimetres as they are written. */
  warning: {
    tight: (p: string, pct: number) => `${p} tira del ${pct}% nel punto segnato in rosso sul corpo: lì il capo stringerà. In Linee, traccia una pince da quel punto a un bordo del pezzo.`,
    edgeOff: (p: string) => `Un bordo di ${p} non ha la lunghezza della linea sul corpo. Sposta la linea o aggiungi una pince.`,
    seamOff: (l: string, mm: string) => `La cucitura ${l} non torna: i due bordi differiscono di ${mm} mm. Sposta la linea o aggiungi una pince.`,
    /** Whole centimetres: the hem of piece `p`, let down, and the body it hangs over. */
    hemNarrow: (p: string, have: number, need: number) =>
      `L’orlo di ${p} è troppo stretto per il corpo che copre: il capo gira ${have} cm dove il corpo ne misura ${need}. Accorcialo o allarga il capo.`,
  },
  /** The same, short, for the line that closes the download. */
  warningShort: {
    tight: (p: string, pct: number) => `${p} tira del ${pct}%`,
    edgeOff: (p: string) => `un bordo di ${p} fuori misura`,
    seamOff: (l: string, mm: string) => `cucitura ${l} diversa di ${mm} mm`,
    hemNarrow: (p: string, have: number, need: number) => `orlo di ${p} stretto: ${have} cm invece di ${need}`,
  },
  note: {
    snug: (p: string, pct: number) =>
      `${p} veste aderente: tira del ${pct}% sul punto più tirato. Va bene per un capo attillato; per più comodità aggiungi una pince o dell’agio.`,
    loose: (p: string, pct: number) => `${p} abbonda (${pct}% in più): va bene per una tela.`,
    /** The zip the user chose is longer than its seam at this size (M8-T09), whole centimetres. */
    closureShort: (p: string, askedCm: number, openCm: number) =>
      `La cerniera di ${askedCm} cm non sta tutta nella cucitura su ${p}: a questa taglia ne serve una di ${openCm} cm.`,
  },
};
