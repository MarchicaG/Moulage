/** What the disk and the desktop shell need: names of files, words of the system dialogs, errors. */
export const shell = {
  pdf: {
    /** The name of a PDF whose garment has none, and its size when it is no size of the table. */
    noName: 'cartamodello',
    madeToMeasure: 'su-misura',
  },
  dialog: {
    /** The kind of file, in the filter of the dialogs. */
    project: 'Progetto Moulage',
    open: 'Apri un capo',
    save: 'Salva il capo',
    savePdf: 'Salva il cartamodello',
  },
  /** By the `kind` of the error of the shell (`files.rs`); `name` is the file, `detail` the words of the system. */
  error: {
    not_writable: (name: string, _detail: string) => `Non posso scrivere in questa cartella («${name}»): scegli un altro posto.`,
    changed: (_name: string, _detail: string) => 'Il file è cambiato fuori da Moulage: salvalo con un altro nome.',
    gone: (name: string, _detail: string) => `Il file o la cartella di «${name}» non esiste più.`,
    bad_path: (_name: string, _detail: string) => 'Percorso non valido.',
    not_a_project: (_name: string, _detail: string) => 'Questo file non è un progetto di Moulage.',
    too_large: (_name: string, _detail: string) => 'Il file è troppo grande per essere un progetto Moulage.',
    not_utf8: (_name: string, _detail: string) => 'Il file non è un progetto Moulage (non è testo).',
    bad_data: (_name: string, _detail: string) => 'Dati da salvare non validi.',
    io: (name: string, detail: string) => `Errore sul disco con «${name}»: ${detail}.`,
  },
};
