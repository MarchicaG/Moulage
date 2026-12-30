/** The pills that open the guide, and its frame. */
export const pills = {
  /** The guide of the first garment (M5-T02): the sentences of the steps are in `ui/guideRecipes.ts`. */
  guide: {
    pillsLabel: 'Come vuoi cominciare?',
    skirt: 'Una gonna, ti guido',
    example: 'Parto da un esempio',
    alone: 'Faccio da me',
    open: 'Guidami',
    close: 'Chiudi la guida',
    /** On a phone, where the lines of a step may be too close together to tap the next one. */
    trace: 'Ricalca per me',
    region: 'Guida',
    step: '{n} di {total}',
    tapMode: 'Tocca {mode} in alto.',
    done: 'Fatto: il PDF è sul tuo computer.',
    /** The guide is open and a file or an example replaced the garment. */
    replaced: 'Hai aperto un altro capo: la guida riparte quando vuoi (Guidami, in Esempi).',
    doneIn: 'Hai fatto la tua prima gonna in {minutes} {unit}.',
    /**
     * Added to the last sentence when the core says the garment is snug (`GuideView.snug`): the
     * same verdict and advice as the note of the table and of the print bar, with the same number.
     */
    snug: "La gonna veste aderente: tira del {n}% sul punto più tirato. Va bene per un capo aderente; per più comodità aggiungi una pince o dell'agio.",
  },
};
