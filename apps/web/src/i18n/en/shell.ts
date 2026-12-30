import type { shell as it } from '../it/shell';

/** What the disk and the desktop shell need: names of files, words of the system dialogs, errors. */
export const shell: typeof it = {
  pdf: {
    noName: 'pattern',
    madeToMeasure: 'made-to-measure',
  },
  dialog: {
    project: 'Moulage project',
    open: 'Open a garment',
    save: 'Save the garment',
    savePdf: 'Save the pattern',
  },
  error: {
    not_writable: (name) => `Moulage cannot write in this folder (“${name}”): choose another place.`,
    changed: () => 'The file was changed outside Moulage: save it under another name.',
    gone: (name) => `The file “${name}” or its folder is no longer there.`,
    bad_path: () => 'The path of the file is not valid.',
    not_a_project: () => 'This file is not a Moulage project.',
    too_large: () => 'The file is too large to be a Moulage project.',
    not_utf8: () => 'The file is not a Moulage project (it is not text).',
    bad_data: () => 'The data to save is not valid.',
    io: (name, detail) => `Disk error with “${name}”: ${detail}.`,
  },
};
