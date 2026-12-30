import type { ExampleName } from '../../core/examples';

/** The examples. */
export const examples = {
  examples: 'Esempi',
  example: {
    gonna: 'Gonna',
    'gonna-ruota': 'Gonna a ruota',
    'gonna-volant': 'Gonna con volant',
    corpetto: 'Corpetto',
    'corpetto-manica': 'Corpetto con manica',
    'manica-sbuffo': 'Manica a sbuffo',
    'manica-lunga': 'Manica lunga',
    pantaloni: 'Pantaloni',
    'pantaloni-patta': 'Pantaloni con la patta',
    tuta: 'Tuta',
    'abito-lungo': 'Abito lungo',
    abito: 'Abito',
    'abito-tasche': 'Abito con tasche',
    'abito-volant': 'Abito con volant',
    camicia: 'Camicia',
    camicetta: 'Camicetta',
    'abito-chemisier': 'Abito chemisier',
    'abito-monospalla': 'Abito monospalla',
  } satisfies Record<ExampleName, string>,
  examplesStart: 'Parti da un esempio:',
  examplesOr: 'oppure apri un esempio:',
  /** `{name}` is the example opened over a document that had lines or pieces. */
  /** The document replaced had unsaved changes: the notice has an "Annulla" button. */
  replacedUnsaved: 'Il capo di prima non era salvato: Annulla per riaverlo.',
  undoAction: 'Annulla',
  /** An example that is a sketch the check refused on this body (M6 review m1): `{why}` is the reason in words, or empty. */
  exampleRefused: 'Questo esempio non si adatta a queste misure{why}.',
  exampleRefusedWhy: {
    tight: ': il capo risulterebbe troppo stretto',
    blocked: ': il capo non si potrebbe stampare',
    offBody: ': alcuni punti cadrebbero fuori dal corpo',
    seamOff: ': le cuciture non tornerebbero',
    wheelOff: ': la ruota non è possibile',
    unreachable: ': alcuni punti non si raggiungono',
  } as Record<string, string>,
  exampleTimedOut: 'L\'esempio ci mette troppo: riprova tra un attimo.',
  exampleOpened: 'Aperto l\'esempio {name}: «Annulla» riporta il lavoro di prima.',
};
