import type { ElasticAt, ElasticProblem } from '../../generated';

/** What opens for the body to pass; `pair`: the same on the other side. */
const opens = (at: ElasticAt, pair: boolean): string => (at === 'waist' ? 'La vita' : at === 'sleeve' ? (pair ? 'Ogni manica' : 'La manica') : pair ? 'Ogni gamba' : 'La gamba');
const passes: Record<ElasticAt, string> = { waist: 'i fianchi', sleeve: 'la mano', leg: 'il piede' };

/** The elastic of a waist, of a sleeve or of a leg (M11). */
export const elastic = {
  name: 'Elastico',
  /** As it is sold: "25 mm". */
  width: (mm: string) => `${mm} mm`,
  slider: 'Larghezza dell’elastico',
  /** Before the tap; what it takes away comes after. */
  offer: {
    waist: 'Vita con elastico: si infila, senza cerniera.',
    sleeve: 'Fondo con elastico: si apre per la mano, poi stringe la manica.',
    leg: 'Fondo con elastico: si apre per il piede, poi stringe la gamba.',
  } satisfies Record<ElasticAt, string>,
  /** After it: what opens and what comes back, whole centimetres. */
  on: (at: ElasticAt, ring: string, worn: string, pair: boolean) => `${opens(at, pair)} si apre a ${ring} cm per far passare ${passes[at]}; l’elastico la riporta a ${worn}.`,
  /** The border lets them through as it was traced. */
  wide: (at: ElasticAt, ring: string, pair: boolean) => `${opens(at, pair)} gira già ${ring} cm e fa passare ${passes[at]}: non si apre di più, e l’elastico non arriccia niente.`,
  darts: 'Le pince puoi toglierle.',
  /** Of the waistband, the facing or the cuff that a tap puts in its place. */
  instead: 'Prende il posto dell’elastico.',
  /** Why something else does not go on its border. */
  here: 'Su questo bordo c’è l’elastico: togli prima quello.',
  /** Beside "open this seam", or alone where no zip is enough. */
  remedyOr: 'Oppure metti l’elastico',
  remedy: 'Metti l’elastico',
  /** On an edge of half a garment, with Mirror off: no border of it can be told. */
  half: 'Questo è mezzo capo: cinturino ed elastico vanno sulla vita intera.',
  mirror: 'Accendi Specchio',
  /** The same where the core would refuse Mirror: no button, and what to do. */
  across: 'Questo è mezzo capo: cinturino ed elastico vanno sulla vita intera. Traccia anche l’altra metà; oppure togli le linee che passano il centro e accendi Specchio.',
  problem: {
    notHere: 'L’elastico va su una vita che si infila, o in fondo a una manica o a una gamba.',
    taken: 'Questo bordo ha già un cinturino, una paramontura, un polsino o un volant: tienine uno.',
    opening: 'A questo bordo arriva una cerniera, uno spacco o dei bottoni: con l’elastico si entra senza.',
    noRoom: 'Questo pezzo qui non si apre abbastanza. Allungalo, o togli le pince.',
    length: 'Questo bordo è troppo corto o troppo lungo per un elastico.',
  } satisfies Record<ElasticProblem, string>,
};
