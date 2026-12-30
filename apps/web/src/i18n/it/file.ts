import type { DocumentRefusal } from '../../generated';

/** The file commands, the resume at startup and the refusals of a file. */
export const file = {
  save: 'Salva',
  saveTitle: 'Scarica il capo come file da tenere o mandare',
  open: 'Apri',
  openTitle: 'Apri un capo salvato',
  new: 'Nuovo',
  newTitle: 'Ricomincia da un capo vuoto: «Annulla» riporta il lavoro di prima',
  group: 'File',
  name: 'Nome del capo',
  namePlaceholder: 'Nome del capo',
  /** The name of the file of a garment without one: lower case, no spaces. */
  defaultFileName: 'progetto',
  saved: (path: string) => `Salvato in ${path}`,
  opened: (name: string) => `Aperto «${name}».`,
  openedUndo: (name: string) => `Aperto «${name}»: «Annulla» riporta il lavoro di prima.`,
  /** Once, when a garment that has one is opened (D220). */
  hemsWidened: 'Un corpetto allungato sotto la vita ora si taglia abbastanza largo da girare attorno ai fianchi. Questo capo ne ha uno: se l’avevi già stampato, ristampalo prima di tagliare.',
  started: 'Capo vuoto: «Annulla» riporta il lavoro di prima.',
  resumed: 'Ripreso da dove eri',
  unsaved: 'Modifiche non ancora salvate: premi «Salva»',
  unsavedMark: 'Non salvato',
  resumeNew: 'Nuovo',
  resumeNewTitle: 'Ricomincia da un capo vuoto («Annulla» riporta questo)',
  resumeRefused: 'Il lavoro dell\'ultima volta non si è potuto riaprire: si riparte da vuoto.',
  saveFailed: 'Il file non si è potuto preparare.',
  shellFailed: 'Il file non si è potuto salvare o aprire.',
  refusal: {
    notAProject: 'Questo file non è un progetto di Moulage.',
    newer: 'Questo progetto è stato salvato con una versione più nuova del programma: aggiorna il programma per aprirlo.',
    otherBody: 'Questo progetto è stato fatto su un altro manichino e qui non si può aprire.',
    invalid: 'Il file è rovinato e non si può aprire: il tuo lavoro è rimasto com\'era.',
    tooLarge: 'Questo progetto ha troppe linee per essere aperto: il tuo lavoro è rimasto com\'era.',
  } satisfies Record<DocumentRefusal['type'], string>,
};
