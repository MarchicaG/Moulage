import type { CentreKind, ExtraKind, FlattenIssueKind, FoldProblem, LapProblem, SpreadProblem } from '../../generated';

/** The ways to cut a centre that are a word alone: buttons have their diameter beside. */
type CentreName = Extract<CentreKind, string>;

/** How an opening that does not fit is put right. */
const closeALittle = 'Richiudi un po\' il bordo, oppure fai doppio tocco sulla maniglia per tornare a ×1';

/** The table of the pattern. */
export const table = {
  emptyHint: 'Crea un pezzo in Pezzi per vederlo steso qui.',
  flatteningHint: 'Sto stendendo i pezzi…',
  stale: 'Aggiorno il pezzo…',
  fit: 'Inquadra tutto',
  fitShort: 'Inquadra',
  divider: 'Sposta il divisore tra corpo e tavolo',
  tabs: 'Corpo o tavolo',
  tabBody: 'Corpo',
  tabTable: 'Tavolo',
  details: 'Dettagli',
  table: 'Tavolo del cartamodello',
  /** How much a piece is short and has to spare, whole percents; `null` for one not worth saying. */
  strain: (tight: number | null, loose: number | null) =>
    [tight === null ? '' : `tira del ${tight}%`, loose === null ? '' : `abbonda del ${loose}%`].filter((t) => t !== '').join(', '),
  /** `strain` when it is the whole sentence, after the name of the piece. */
  strainOnBody: (strain: string) => `${strain} rispetto al corpo`,
  /** After the sentence of a piece that pulls: what it has to spare is somewhere else on it, and is said apart. */
  spareElsewhere: (loose: number) => `Altrove abbonda del ${loose}%.`,
  legend: 'Legenda',
  sewCentre: 'Cuci il centro',
  /** A piece refused on the fold, where another place already says why. */
  foldShort: 'il centro è sulla piega',
  legendSeam: 'Cucitura',
  legendDart: 'Pince',
  legendWarn: 'Avviso',
  legendFold: 'Piega',
  legendCut: 'Taglio',
  legendNotch: 'Tacca',
  grain: 'drittofilo',
  /** `mm` is the difference, "3,2" or "12". */
  seamDiff: (mm: string) => `Questi due bordi differiscono di ${mm} mm: sposta la linea o aggiungi una pince`,
  hemName: 'Orlo',
  freeName: 'Bordo libero',
  /** The letters of the seams on the selected line. */
  seamName: (letters: readonly string[]) => (letters.length === 1 ? `Cucitura ${letters[0]}` : `Cuciture ${letters.join('+')}`),
  dartName: (letter: string) => `Pince ${letter}`,
  /** The readout of an edge is in centimetres, as a tape measure reads: `size` comes with its unit ("1,5 cm"). */
  allowance: (size: string) => `margine ${size}`,
  hemDrop: (size: string) => `allungato di ${size}`,
  hemHandle: 'Trascina in basso per allungare l\'orlo',
  /** Beside the finger while the hem is dragged; `notYet` while it is dragged up and does not fit yet. */
  hemDragged: (mm: number, notYet: boolean) => `orlo +${mm} mm${notYet ? ' · non entra ancora' : ''}`,
  /** The word along the fold of a piece on the fold. */
  foldMark: 'piega',
  /** The name of a centre edge in the row of the edge: a seam has its letter, the others these. */
  foldName: 'Piega',
  centreOpenName: 'Centro aperto',
  centreButtonsName: 'Centro con bottoni',
  /** The three ways to cut a centre, on the three chips of the row of the edge. */
  centreGroup: 'Come si taglia il centro',
  centreKind: { fold: 'Piega', seam: 'Cucitura', open: 'Aperto' } satisfies Record<CentreName, string>,
  /** The fourth chip, and under it the three sizes of button, by diameter. */
  buttons: 'Bottoni',
  buttonSizeGroup: 'Grandezza dei bottoni',
  buttonSize: { 10: 'Camicia', 15: 'Abito', 22: 'Giacca' },
  buttonsHelp: (mm: number) => `Bottoni da ${mm} mm: le due parti si sormontano, asole a destra e bottoni a sinistra.`,
  /** Before the tap (`InteractionView.buttonsShut`). `at`: where the garment opens now, one of `zip.place`. */
  buttonsShut: {
    first: (at: string) => `Il capo si apre${at}. I bottoni qui prendono il posto di quell’apertura, e non ci si entra più. Metti prima una cerniera lì, poi i bottoni.`,
    instead: 'Con i bottoni qui il capo non si infila più: si fermano più in alto di quanto serve. Usa una cerniera su questo centro.',
    none: 'Con i bottoni qui il capo non si infila più.',
  },
  buttonsProblem: {
    short: 'Il centro è troppo corto per due bottoni.',
    bent: 'Qui il centro non è dritto: i bottoni non ci stanno.',
    shape: 'Il pezzo ha una forma troppo difficile vicino al centro: i bottoni non ci stanno.',
    closure: 'Al centro c’è la cerniera o lo spacco: per i bottoni toglilo prima.',
    beyond: 'Oltre la cucitura il centro è aperto o ha altri bottoni: metti gli stessi anche lì, oppure cucilo.',
    crotch: 'Qui il centro passa sotto il cavallo: resta cucito, i bottoni non ci stanno.',
  } satisfies Record<LapProblem, string>,
  centreHelp: {
    fold: 'Piega: si taglia sul tessuto piegato in doppio, senza cucitura.',
    seam: 'Cucitura: le due metà si cuciono al centro.',
    open: 'Aperto: resta aperto, per esempio per indossare il capo.',
  } satisfies Record<CentreName, string>,
  /** The opening of an edge (D51): the ratio "1,6", and the millimetres it adds. */
  /** An edge opened: how much longer it is now, and by how many times. */
  spreadOpens: (size: string, ratio: string) => `si apre di ${size} (×${ratio})`,
  /** The fan of a piece along a hem, degrees. */
  fan: (deg: string) => `a ventaglio di ${deg}°`,
  /** An opening that does not fit, after what was asked. */
  notFit: (asked: string) => `${asked} · non entra`,
  /** The turn of the whole garment, by its degrees. */
  wheel: { 90: 'un quarto di ruota', 180: 'mezza ruota', 270: 'tre quarti di ruota', 360: 'ruota intera' },
  spreadHandle: 'Trascina lungo il bordo per aprirlo. Doppio tocco: torna a ×1',
  /** A line tied in: from the printed length to the one sewn, mm. */
  gatherFrom: (from: number, to: number) => `arricciare da ${from} a ${to} mm`,
  easeFrom: (from: number, to: number) => `molleggiare da ${from} a ${to} mm`,
  /** The same in the readout of the edge: what the edge does, `to` with its unit. */
  gathers: (from: string, to: string) => `si arriccia da ${from} a ${to}`,
  eases: (from: string, to: string) => `si molleggia da ${from} a ${to}`,
  /** The one word on an added piece too small on screen for its name: what it is, not where. */
  extraWord: {
    waistband: 'Cinturino',
    facing: 'Paramontura',
    pocket: 'Sacco',
    frontFacing: 'Paramontura',
    flyFacing: 'Finta',
    flyShield: 'Controfinta',
    flounce: 'Volant',
    collarStand: 'Listino',
    collar: 'Colletto',
    cuff: 'Polsino',
    casing: 'Coulisse',
  } as Record<ExtraKind, string>,
  /** The switch of a free edge that is opened: gathered back to its length before (a puff sleeve with an elastic) or left flared. */
  gatherSwitch: 'Arriccia',
  gatherHelp: 'Il bordo aperto va ripreso con un\'arricciatura alla misura di prima.',
  copies: 'Tagliare 2, uno in specchio',
  copiesMark: '× 2',
  /**
   * What to do about a flattening problem (D45). `flipped` and `overlap` block the print; `tight` is
   * the common one (the fabric pulls: it does not reach the body); `loose` is a note, not a warning
   * (some fabric to spare makes a soft fold); `edgeOff` is a safety net, since the flattening makes
   * the outline as long as the lines on the body. `{n}` is a whole percent.
   */
  issue: {
    flipped: 'Il pezzo si ripiega su sé stesso. In Linee, traccia una pince da dentro il pezzo a un bordo, o una linea che lo divide',
    overlap: 'Il pezzo si sovrappone a sé stesso: sposta la pince o dividilo con una linea',
    edgeOff: 'Un bordo non torna con la linea sul corpo: prova a dividere il pezzo con una linea',
    tight: 'Qui il tessuto tira. In Linee, traccia una pince dal punto rosso sul corpo a un bordo del pezzo',
    snug: 'Qui il tessuto tira un poco ({n}%): va bene per un capo aderente. Per più comodità aggiungi una pince o dell\'agio.',
    loose: 'Qui il tessuto abbonda un poco: va bene per una tela',
    failed: 'Non riesco a stendere questo pezzo: sposta una sua linea o dividilo con un\'altra',
  } satisfies Record<FlattenIssueKind, string>,
  /**
   * What the core could not do for a piece (`refused`), after its name. The hem has two texts: while
   * it is dragged the drag stops at the last length that fits; at rest a length kept in the document
   * that no longer fits (another size, a line moved) is not drawn until it is shortened.
   */
  refusal: {
    hemHeld: 'l\'orlo si ferma qui: più in basso i bordi che ci arrivano si incrocerebbero',
    hemCrossing: 'l\'orlo non entra: più in basso i bordi che ci arrivano si incrocerebbero. Trascinalo in su per accorciarlo',
    /** `p` is the piece that stops it, when it is not the one named at the start of the line. */
    hemHeldBy: (p: string) => `l'orlo si ferma qui: più in basso i bordi di ${p} si incrocerebbero`,
    hemCrossingBy: (p: string) => `l'orlo non entra: i bordi di ${p} si incrocerebbero. Trascinalo in su per accorciarlo, o allarga ${p}`,
    /** While a hem that does not fit is dragged up: it is getting shorter, not yet in. */
    hemShorter: (mm: number) => `stai accorciando l'orlo: a +${mm} mm non entra ancora, continua in su`,
    cutCrossing: 'il pezzo si sovrappone a sé stesso, quindi non ha una linea di taglio',
    cutPinched: 'due margini si toccano in un punto: allarga o stringi un margine di un millimetro',
  },
  /**
   * An opening the pieces do not bear, by why, with the two ways back. A ratio goes on being written
   * while its handle is dragged past it; a fan stops at the last that fits, so this is for a value
   * already written (another size, a line moved). `p` is the piece that does not bear it, `null` for
   * the one named at the start of the line. Said without naming slits: `turn` is a fan too wide for
   * how long the piece is, `crossing` an outline that would cross itself (often near a dart), `hinge`
   * nothing to turn on.
   */
  spreadRefusal: {
    crossing: (p) => `questa apertura non entra: due parti di ${p ?? 'questo pezzo'} finirebbero una sull’altra (succede spesso vicino a una pince). ${closeALittle}`,
    turn: (p) => `questa apertura non entra: è troppo larga per la lunghezza di ${p ?? 'questo pezzo'}. ${closeALittle}`,
    hinge: (p) => `questo bordo non si apre: ${p ?? 'il pezzo'} non ha dove girare (succede vicino a una pince). Fai doppio tocco sulla maniglia per tornare a ×1`,
    selfSeam: (p) =>
      `${p === null ? 'qui il pezzo è cucito con sé stesso: questa linea non si può aprire' : `questa linea non si può aprire: qui si cuciono insieme due bordi di ${p}`}. Sposta la linea, oppure fai doppio tocco sulla maniglia per tornare a ×1`,
  } satisfies Record<SpreadProblem, (p: string | null) => string>,
  /** Why a piece cannot lie on the fold, after its name: each says what to do. */
  foldRefusal: {
    twoFolds: 'tocca il centro davanti e il centro dietro: non può stare sulla piega da tutti e due i lati. Scegli Cucitura o Aperto per uno dei due.',
    bent: 'ha il centro non dritto (succede sotto il cavallo o con una pince): non si può tagliare sulla piega. Scegli Cucitura per il suo centro.',
    across: 'passa oltre il centro: sulla piega il pezzo coprirebbe la sua altra metà. Scegli Cucitura per il centro o sposta la linea che lo supera.',
  } satisfies Record<FoldProblem, string>,
};
