import type { FabricPreset, Measurement } from '../../generated';

/** The body panel: size, measurements, dress form, ease, the garment worn. */
export const body = {
  bodyTitle: 'Corpo',
  sizes: 'Taglia',
  measurements: 'Misure',
  form: 'Manichino',
  formHelp: {
    on: 'Traccia e stendi come su un manichino da sartoria: il tessuto passa sopra le rientranze del corpo.',
    off: 'Spento: linee e cartamodello seguono la pelle, rientranze comprese.',
  },
  /** The switch "Addosso": the garment as real cloth on the body (M4). */
  worn: {
    title: 'Addosso',
    redrape: 'Rimetti addosso',
    /** Until the first time the cloth is pulled (Corpo). */
    pullHint: 'Trascina il tessuto per tirarlo.',
    /** The same where the finger points: a drag at once turns the view (D160). */
    pullHintTouch: 'Tieni premuto sul tessuto, poi trascina per tirarlo.',
    /** The five fabrics beside the switch, in the order of the core (M4-T24). */
    fabricsLabel: 'Tessuto',
    fabrics: [
      { key: 'tela', name: 'Tela' },
      { key: 'jeans', name: 'Jeans' },
      { key: 'seta', name: 'Seta' },
      { key: 'jersey', name: 'Jersey' },
      { key: 'lana', name: 'Lana' },
    ] satisfies readonly { key: FabricPreset; name: string }[],
    state: { preparing: 'si prepara', falling: 'cade', still: 'fermo' },
    unavailable: {
      noPieces: 'Non c’è ancora un capo da mettere addosso: traccia le linee in Linee, poi tocca una zona in Pezzi, o apri un esempio.',
      notSewn: 'Il cartamodello non si cuce: una cucitura resta aperta. Guarda in Cartamodello se manca un pezzo, o annulla l’ultima modifica.',
      notMeshed: 'Un pezzo ha un bordo troppo corto o che si tocca: sposta la linea lì vicino.',
      notBuilt: 'Questo capo non si riesce a preparare per provarlo addosso: dividi con una linea il pezzo più grande, o annulla l’ultima modifica.',
      notPlaced: 'Un pezzo non si appoggia sul corpo: sposta una delle sue linee, o annulla l’ultima modifica.',
      deviceLimits: 'Questo dispositivo non regge il capo addosso: tutto il resto funziona.',
      tooBig: 'Questo capo è troppo grande per vederlo addosso: accorcialo o stringilo.',
      deviceLost: 'La scheda grafica si è interrotta: riprova.',
      unstable: 'Questo capo non riesce a cadere addosso: tocca «Rimetti addosso» o sposta una linea.',
      fellOff: 'Il capo non sta su: scivola via dal corpo.',
    },
    /** Added to `fellOff` while the mirror is off: half a garment cannot stay on (R11 of the M4 plan). */
    fellOffMirror: 'Accendi Specchio per provarlo addosso.',
  },
  ease: {
    title: 'Vestibilità',
    help: 'Quanto il capo sta largo sul corpo.',
    slider: 'Vestibilità in millimetri',
    presets: [
      { name: 'Aderente', mm: 0 },
      { name: 'Giusta', mm: 5 },
      { name: 'Comoda', mm: 10 },
      { name: 'Morbida', mm: 20 },
    ],
    none: 'Il capo sta sul corpo, senza margine.',
    /** Where each gain is, in the order of the core (`AvatarView.easeGainMm`). */
    at: ['al seno', 'in vita', 'ai fianchi'],
    /** Under the gains, while the core holds the ease at the waist (`AvatarView.waistHeld`). */
    waistHeld: 'In vita resta aderente, così il capo sta su.',
    /** The same for a garment without straps (`AvatarView.bustHeld`). */
    bustHeld: 'Al seno resta aderente, così il capo sta su.',
  },
  /** After a value typed past an end of the slider, which the row went back to. */
  measureLimit: { min: (cm: string) => `Al minimo può essere ${cm}`, max: (cm: string) => `Al massimo può essere ${cm}` },
  notReached: 'Non raggiungibile, ottenuto',
  measurement: {
    height: 'Altezza',
    bust: 'Seno',
    underbust: 'Sotto il seno',
    waist: 'Vita',
    hips: 'Fianchi',
    shoulders: 'Spalle',
    armLength: 'Lunghezza braccio',
    rise: 'Altezza cavallo',
  } satisfies Record<Measurement, string>,
};
