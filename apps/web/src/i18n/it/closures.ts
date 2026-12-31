import type { BandProblem, ClosureLevel, ClosurePlace, ClosureProblem, CollarProblem, CuffProblem, FacingProblem, FlyProblem, PocketProblem, PocketSides, FlounceLeftOut, FlounceProblem } from '../../generated';

/** Zip, fly, slit, waistband, facing, collar, cuff, pocket and flounce. */
export const closures = {
  /** The zip of a seam (M8-T13): the switch, one sentence under it, and the step of the sewing. */
  zip: {
    name: 'Cerniera',
    length: '{n} cm',
    offer: 'Apre questa cucitura per infilare il capo.',
    drag: 'Trascina il cursore per la lunghezza; due tocchi e la togli.',
    whole: 'Arriva in fondo alla cucitura, a ogni taglia.',
    left: 'Solo a sinistra.',
    right: 'Solo a destra.',
    held: 'Più giù la stoffa è arricciata: la cerniera si ferma qui.',
    short: 'La volevi di {n} cm, ma a questa taglia la cucitura è più corta.',
    moved: 'L’ho spostata di poco: un pezzetto di cucitura più corto di 2 cm non si cuce bene.',
    problem: {
      gathered: 'Qui la stoffa è arricciata: una cerniera non ci sta.',
      noRoom: 'Questa cucitura è troppo corta per una cerniera.',
      taken: 'Qui c’è già un’altra cerniera.',
      /** Only of a slit. */
      notAtHem: 'Questa cucitura non sale da un orlo: uno spacco parte da lì.',
      /** Only of a slit. */
      band: 'Il bordo in fondo ha un cinturino: uno spacco lì non si può aprire.',
      buttons: 'Su questo centro ci sono i bottoni, quindi la lampo non ci sta: scegli un’altra cucitura.',
      /** `{p}`: where the garment opens now, one of `place`. */
      shutOut: 'Il capo si apre{p}. Una cerniera qui prende il posto di quell’apertura, e non ci si entra più. Metti prima una cerniera lì, poi questa.',
      unsewn: 'La sua linea non cuce più due pezzi: rimetti il pezzo o la cucitura che manca, o spegni la cerniera.',
    } satisfies Record<ClosureProblem, string>,
    step: 'Monta la cerniera',
    stepLong: 'Monta la cerniera di {n} cm',
    place: { centreFront: ' al centro davanti', centreBack: ' al centro dietro', left: ' sul lato sinistro', right: ' sul lato destro', line: '' } satisfies Record<ClosurePlace, string>,
    /** After the place, when another zip is at the same place (`ClosureView.level`). */
    level: { top: ', in alto', hem: ', verso l’orlo' } satisfies Record<ClosureLevel, string>,
    /** The slider on the table, for who points at it. */
    slider: 'Cursore della cerniera: trascinalo lungo la cucitura',
  },
  /** The fly over the zip of the trousers (M8): the switch beside the zip, one sentence, the line on the front and the step of the sewing. */
  fly: {
    name: 'Coperta dalla patta',
    /** While there is no zip yet, and a tap would put one with its fly. */
    offer: 'Apre il davanti per infilare il capo. Una striscia di stoffa, la patta, nasconde la cerniera.',
    on: 'Nasconde la cerniera: in più tagli finta e controfinta.',
    moved: 'L’ho accorciata di poco: più giù il davanti curva e la patta farebbe pieghe.',
    /** After each reason. */
    plain: 'Resta la cerniera semplice.',
    problem: {
      notWaist: 'La patta parte dalla vita, e qui il centro davanti comincia altrove.',
      curved: 'Qui il centro davanti è troppo curvo: la patta farebbe pieghe.',
      short: 'Qui il centro davanti è troppo corto per la patta.',
      shape: 'Accanto al centro non c’è posto per la patta: il davanti è troppo stretto, o c’è una pince.',
    } satisfies Record<FlyProblem, string>,
    /** In the key of the lines, while there is a fly. */
    stitch: 'Cucitura della patta, solo sul davanti destro',
    step: ' con la patta: la finta sul davanti destro, la controfinta sotto il sinistro; per ultima, dal dritto, la cucitura a J',
  },
  /** The slit at the hem (M8): the switch, one sentence, and the step of the sewing. Side and place are said as for the zip. */
  slit: {
    name: 'Spacco',
    offer: 'Lascia aperta la cucitura in fondo, per camminare meglio.',
    drag: 'Trascina la maniglia per l’altezza; due tocchi e lo togli.',
    /** In Linee, where the slit has no handle. */
    onBody: 'L’altezza si regola nel Cartamodello.',
    /** The one sentence of a phone while neither switch is on. */
    offerBoth: 'Cerniera in alto per infilarlo, spacco in fondo per camminare.',
    held: 'Lo spacco si ferma qui: più su non c’è posto.',
    short: 'Lo volevi di {n} cm, ma a questa taglia ce ne stanno meno.',
    problem: {
      gathered: 'Qui la stoffa è arricciata: uno spacco non ci sta.',
      noRoom: 'Per uno spacco non c’è posto: la cerniera, i fianchi o un’altra cucitura sono troppo vicini.',
      taken: 'Qui c’è già un altro spacco.',
      notAtHem: 'Questa cucitura non arriva più all’orlo: lo spacco qui non si può fare.',
      band: 'Il bordo in fondo ha un cinturino: per lo spacco togli prima quello.',
      buttons: 'Il centro ha i bottoni: per lo spacco togli prima quelli.',
      /** Only of a zip. */
      shutOut: 'Con lo spacco solo qui il capo non si infila più.',
      unsewn: 'La sua linea non cuce più due pezzi: rimetti il pezzo o la cucitura che manca, o spegni lo spacco.',
    } satisfies Record<ClosureProblem, string>,
    step: 'Rifinisci i bordi dello spacco, stirali verso il rovescio, cucili e ferma la cima',
    stepLong: 'Spacco di {n} cm{p}: rifinisci i due bordi, stirali verso il rovescio, cucili e ferma la cima',
    /** The handle on the table, for who points at it. */
    handle: 'Maniglia dello spacco: trascinala lungo la cucitura',
  },
  /** The switch "Cinturino" of the waist (M8-T18). */
  band: {
    name: 'Cinturino',
    /** `{n}`: "4" or "4,5". */
    height: '{n} cm',
    slider: 'Altezza del cinturino',
    offer: 'Una fascia dritta cucita sulla vita.',
    /** `{n}` is the waist, whole centimetres. */
    on: 'Trascina per l’altezza. Gira {n} cm.',
    overlap: 'Trascina per l’altezza. Gira {n} cm, più {m} cm per il bottone.',
    shaped: 'Qui la vita è molto curva: un cinturino dritto può fare pieghe. Meglio sagomato: traccia una linea sotto la vita e fanne un pezzo.',
    problem: {
      notClosed: 'Questo bordo non fa tutto il giro: per il cinturino serve il capo intero.',
      notAround: 'Questo bordo non fa il giro del corpo: per il cinturino serve la vita di un capo intero.',
      sewn: 'Qui c’è già una cucitura: il cinturino va su un bordo libero.',
      taken: 'Questo bordo ha già un cinturino.',
      length: 'Questo bordo è troppo corto o troppo lungo per un cinturino.',
      slit: 'Da questo bordo parte uno spacco: per il cinturino togli prima quello.',
    } satisfies Record<BandProblem, string>,
  },
  /** The switch "Paramontura" of a border (M8). */
  facing: {
    name: 'Paramontura',
    /** Said in every sentence of one that is there or offered. */
    inside: 'Sta dentro il capo: addosso non si vede.',
    offer: 'Paramontura: una striscia di tessuto che rifinisce il bordo.',
    insteadOfBand: 'Prende il posto del cinturino.',
    /** `{n}` is its width: "6" or "4,5". */
    wide: 'Larga {n} cm.',
    narrower: 'Qui ci sta larga solo {n} cm.',
    turned: 'Vicino all’apertura le punte si ripiegano in dentro.',
    problem: {
      notClosed: 'Questo bordo non fa tutto il giro: per la paramontura serve il capo intero.',
      sewn: 'Qui c’è già una cucitura, per esempio quella della manica: la paramontura va su un bordo libero.',
      taken: 'Questo bordo ha già una paramontura.',
      band: 'Qui c’è il cinturino: fa già lui il bordo. Toglilo per avere la paramontura.',
      collar: 'Qui c’è il colletto: finisce già lui lo scollo. Toglilo per avere la paramontura.',
      slit: 'Da questo bordo parte uno spacco: per la paramontura togli prima quello.',
      gathered: 'Qui la stoffa è arricciata: la paramontura non ci sta. Rifinisci il bordo con una striscia tagliata in sbieco.',
      narrow: 'Qui non c’è posto per una paramontura. Rifinisci il bordo con una striscia tagliata in sbieco.',
      shape: 'Questo bordo ha una forma troppo difficile per una paramontura. Rifiniscilo con una striscia tagliata in sbieco.',
    } satisfies Record<FacingProblem, string>,
  },
  /** The shirt collar of a neckline (M10), and the choice it is part of: bias strip, facing or collar. */
  collar: {
    name: 'Colletto',
    bias: 'Sbieco',
    group: 'Come si finisce lo scollo',
    biasOn: 'Una striscia tagliata in sbieco rifinisce lo scollo.',
    buttoned: 'Un colletto da camicia con il listino, che si abbottona davanti.',
    /** The stand ends at the centre front, with nothing to button. */
    flush: 'Un colletto da camicia con il listino: i capi si toccano davanti, metti un gancetto.',
    /** Said before the tap. */
    addsButtons: 'Il colletto aggiunge i bottoni sul davanti.',
    /** After `problem.shutOut`, where a zip lets the wearer in; then the button that puts it. */
    zipHelp: 'Con una cerniera sul davanti ci sta.',
    zip: 'Metti la cerniera',
    problem: {
      notNeckline: 'Il colletto da camicia va sullo scollo di un capo intero: questa linea non lo è.',
      taken: 'Questo scollo ha già un colletto.',
      notFront: 'Il colletto da camicia si apre al centro davanti. Sposta lì l’apertura, o usa la paramontura.',
      closed: 'Il davanti è chiuso, e il colletto non ha dove aprirsi: metti i bottoni sul davanti.',
      buttons: 'Qui il davanti non può avere i bottoni, e il colletto non avrebbe dove aprirsi.',
      shutOut: 'Il colletto vuole il davanti aperto, ma i bottoni si fermano al cavallo: il capo non si infilerebbe più.',
      wide: 'Questo scollo è troppo lontano dal collo: il colletto resterebbe staccato. Ricalca la base del collo, o usa la paramontura.',
      tight: 'Lo scollo è più stretto del collo: disegnalo un po’ più in basso.',
      short: 'Troppo corto per un colletto: almeno 28 cm di giro.',
      flounce: 'Qui è già cucito il volant.',
      shape: 'Per questo scollo il colletto non si può tagliare.',
    } satisfies Record<CollarProblem, string>,
  },
  /** The cuff of a sleeve (M10). */
  cuff: {
    name: 'Polsino',
    slider: 'Altezza del polsino',
    /** Lengths as "6 cm"; `seam` is the letter of the seam of the sleeve, `pair` when there are two sleeves. */
    offer: 'Una fascia piegata cucita sul fondo della manica.',
    closed: 'Chiuso: la mano passa.',
    /** After either: where the sleeve ends; the line goes up by the height of the cuff. */
    ends: 'La manica finisce dove l\'hai disegnata.',
    /** After that, at the highest there is room for. */
    most: 'Più alto non ci sta: sopra, la manica è troppo corta.',
    /** Before the tap, where not even the lowest has room. */
    noRoom: 'Qui non c’è posto per un polsino: tra il fondo della manica e la linea sopra servono almeno 6 cm.',
    opens: (open: string, seam: string | null, pair: boolean) =>
      `Si apre di ${open} sulla cucitura${seam === null ? '' : ` ${seam}`}, 1 bottone${pair ? ' per manica' : ''}.`,
    problem: {
      notSleeve: 'Il polsino va sul fondo di una manica: questa linea non lo è.',
      taken: 'Questo fondo manica ha già un polsino.',
      slit: 'Da questo bordo parte uno spacco: per il polsino togli prima quello.',
      flounce: 'Qui è già cucito il volant.',
      noSeam: 'La mano non passa e la cucitura della manica è troppo corta per restare aperta: allarga il fondo della manica.',
      length: 'Troppo corto per un polsino: almeno 15 cm.',
    } satisfies Record<CuffProblem, string>,
  },
  /** The switch "Tasca" of a side seam (M8). */
  pocket: {
    name: 'Tasca',
    inside: 'Sta dentro il capo: addosso non si vede.',
    offer: 'Un sacco dentro la cucitura del fianco.',
    /** `{n}` is the opening for the hand, cm. */
    opening: 'Apertura per la mano di {n} cm.',
    sides: { both: 'Una per lato.', right: 'Solo a destra: a sinistra la cucitura si apre.', one: '' } satisfies Record<PocketSides, string>,
    problem: {
      short: 'Sotto qui il capo è troppo corto per una tasca.',
      zip: 'Su questa cucitura c’è la cerniera: la tasca non ci sta.',
      slit: 'Su questa cucitura c’è uno spacco: per la tasca togli prima quello.',
      gathered: 'Qui la stoffa è arricciata: una tasca non ci sta.',
      facing: 'Tra la paramontura e il punto dove il fianco cambia linea non c’è posto per la tasca: usa il cinturino.',
      shape: 'Questa cucitura ha una forma troppo difficile per una tasca.',
      unsewn: 'La sua linea non cuce più due pezzi: rimetti il pezzo o la cucitura che manca, o spegni la tasca.',
    } satisfies Record<PocketProblem, string>,
  },
  /** The switch "Volant" of a border or of a seam (M8; "flounce" in the code), and its two handles. */
  flounce: {
    name: 'Volant',
    waves: { few: 'poche onde', medium: 'onde medie', many: 'tante onde' } satisfies Record<'few' | 'medium' | 'many', string>,
    offer: 'Volant: una striscia di stoffa che cade a onde da questa linea.',
    drag: 'Sul tavolo trascina le due maniglie: una regola l’altezza, l’altra le onde.',
    onBody: 'Altezza e onde si regolano nel Cartamodello, o in Corpo con il capo addosso.',
    tight: 'Così basso non può avere più onde: prima fallo più alto.',
    /** `{l}` is its letter on the table. */
    elsewhere: 'Il capo ha già un volant, quello con la lettera {l}: togli prima quello.',
    /** After a reason, with the switch on. */
    without: 'Finché è così il capo resta senza volant.',
    sliders: { depth: 'Altezza', waves: 'Onde' },
    handles: { depth: 'Maniglia del volant: trascinala per cambiare l’altezza', waves: 'Maniglia del volant: trascinala di lato per avere più o meno onde' },
    problem: {
      notClosed: 'Il volant vuole il capo intero, e qui ne manca una parte. Aggiungi prima i pezzi che mancano.',
      sewn: 'Il volant non ci sta su una pince: mettilo su un bordo o su una cucitura tra due pezzi.',
      opening: 'Il volant non ci sta in una cucitura che si apre (cerniera, spacco, tasca o per infilare il capo): mettilo su un’altra linea.',
      centre: 'Il volant non ci sta in una cucitura che attraversa il centro del corpo: mettilo su un bordo o su una cucitura del fianco.',
      band: 'Il volant non ci sta dove c’è il cinturino: togli prima il cinturino.',
      facing: 'Il volant non ci sta dove c’è la paramontura: togli prima la paramontura.',
      collar: 'Il volant non ci sta dove c’è il colletto: togli prima il colletto.',
      cuff: 'Il volant non ci sta dove c’è il polsino: togli prima il polsino.',
      buttons: 'Il volant non ci sta su un bordo che finisce ai bottoni: mettilo su un’altra linea, oppure cuci il centro di questo pezzo.',
      openings: 'Il volant non ci sta su una linea che si apre in due punti, o da un lato solo del corpo: mettilo su un’altra linea.',
      short: 'Il volant vuole una linea di almeno 15 cm, e questa è più corta: mettilo su un’altra linea.',
      long: 'Il volant vuole una linea di 10 metri al massimo, e questa è più lunga: mettilo su una più corta.',
      shape: 'Per questa linea il volant non si riesce a tagliare: mettilo su un’altra.',
    } satisfies Record<FlounceProblem, string>,
    /** The garment worn is without it. */
    leftOut: {
      tooLarge: 'Addosso il volant non si vede: è troppo grande da mostrare.',
      notMeshed: 'Addosso il volant non si vede: ha una forma troppo difficile da mostrare.',
      crossing: 'Addosso il volant non si vede: qui si intreccerebbe con il capo.',
      tangled: 'Addosso il volant non si vede: qui la sua stoffa si aggroviglia mentre cade.',
    } satisfies Record<FlounceLeftOut, string>,
    inPattern: 'Nel cartamodello c’è: si stampa e si cuce come sempre.',
  },
};
