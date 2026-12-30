import type { print as it } from '../it/print';
import { listOf } from '../list';

/** The print bar. */
export const print: typeof it = {
  open: 'Print',
  close: 'Close',
  region: 'Print the pattern',
  paper: 'Paper',
  a4: 'A4 to tape at home',
  a0: 'A0 for the copy shop',
  a4Explain: 'Print at home on A4 and tape the sheets by their letters and marks.',
  a0Explain: 'Large sheets for a copy shop to print: nothing to tape together.',
  sheets: (n) => (n === 0 ? 'No sheet to print.' : n === 1 ? 'You need 1 sheet.' : `You need ${n} sheets.`),
  a4Cover: (all) => (all === null ? 'Plus instructions.' : `With the instructions, ${all} pages.`),
  a0Cover: (n, all) =>
    n === null
      ? 'The instructions are in the same PDF, on A4 pages: print them at home. Take only the A0 sheets to the copy shop.'
      : `The instructions are in the same PDF, on ${n} A4 ${n === 1 ? 'page' : 'pages'}: print them at home. Take only the A0 sheets to the copy shop. ${all} pages in all.`,
  name: 'Name of the garment (optional)',
  namePlaceholder: 'Garment name',
  download: 'Download the PDF',
  downloadAnyway: 'Download anyway',
  downloadConfirm: 'Download anyway: tap again',
  confirm: 'There are still open warnings, just above. If you want to print all the same, tap the button again.',
  warningsTitle: 'Before you print',
  notesTitle: 'Good to know',
  savedWith: (n, list) =>
    `PDF downloaded with ${n} ${n === 1 ? 'warning' : 'warnings'}: ${list}. Print at 100%, without fitting to the page, and measure the test square.`,
  ready: (pages) => `PDF ready: ${pages === 1 ? '1 page' : `${pages} pages`}. Print at 100%, without fitting to the page, and measure the test square.`,
  saved: (path) => `Saved in ${path}`,
  refusal: {
    noPieces: () => 'There is no piece yet: make one in Pieces.',
    suspended: (p) => `${p} cannot be printed: change its lines before you print.`,
    flipped: (p) => `${p} folds back on itself. In Lines, draw a dart from inside it to an edge, or a line across it.`,
    overlap: (p) => `${p} overlaps itself: move a dart or divide it with a line before you print.`,
    notFlattened: (p) => `${p} cannot be laid flat: change its lines and try again.`,
    cutCrossing: (p) => `The outline of ${p} crosses itself: move the seam allowances apart or change the lines.`,
    cutPinched: (p) => `Two seam allowances of ${p} touch at one point: make one of them smaller.`,
    tooLarge: (p) => `${p} does not fit on an A0 sheet: choose A4 to tape together.`,
    tooManyPages: () => 'It would take too many sheets: choose A0 or make the garment smaller.',
    hemRefused: (p) => `The longer hem does not fit in ${p}: drag the handle to shorten it, or make the piece wider, before you print.`,
    spreadRefused: (p) => `The opening does not fit in ${p}: drag the handle to close the edge a little, or double-tap the handle to go back to ×1, before you print.`,
  },
  suspendedNotDisk: (p) =>
    `${p} cannot be laid flat as one piece: add a line that opens it (from one edge to the other, or from the edge to the area inside) before you print.`,
  suspendedNotWearable: (p) => `${p} takes in parts a garment does not cover, such as the head: make it smaller with other lines before you print.`,
  foldRefusal: {
    twoFolds: (p) => `${p} touches the centre front and the centre back: it cannot lie on the fold on both sides. Choose Seam or Open for one of the two, then print.`,
    bent: (p) => `The centre of ${p} is not straight (it happens below the crotch or with a dart): it cannot be cut on the fold. Choose Seam for its centre, then print.`,
    across: (p) => `${p} goes past the centre: folded, it would cover its other half. Choose Seam for the centre, or move the line that goes past it, then print.`,
  },
  nested: {
    title: 'Other sizes (IT) on the same sheet',
    help: 'Each size has its own line: the largest is solid, the others are dashed.',
    ownMeasures: 'To print more sizes together, first choose a size in Body: this body has measurements of its own.',
    sheetsLater: 'The sheets are counted once the sizes are checked.',
    waiting: 'Waiting for the sizes to be checked…',
    refusal: {
      unknownSize: (n) => `Size IT ${n} is not one of the sizes in the table.`,
      blocked: (n, why) => `Size IT ${n} cannot be printed: ${why}`,
      warning: (n, why) => `Size IT ${n} has a warning: ${why}`,
      paper: (_, why) => why,
    },
    structure: (n, other, piece, goes) => {
      const why =
        piece === null
          ? `The pieces at size IT ${n} are not the same as at IT ${other}: usually one line reaches another at one size and stops short of it at the other.`
          : `The edges of ${piece} at size IT ${n} are not the same as at IT ${other}.`;
      const what = goes.length === 0 ? `Print IT ${n} on its own.` : `With IT ${n} you can print ${listOf(goes.map((g) => `IT ${g}`), 'and')}.`;
      return `${why} ${what}`;
    },
  },
  warning: {
    tight: (p, pct) => `${p} stretches by ${pct}% at the red mark on the body: the garment will be too tight there. In Lines, draw a dart from the mark to an edge of the piece.`,
    edgeOff: (p) => `One edge of ${p} is not as long as its line on the body. Move the line or add a dart.`,
    seamOff: (l, mm) => `Seam ${l} does not match: its two edges differ by ${mm} mm. Move the line or add a dart.`,
    hemNarrow: (p, have, need) => `The hem of ${p} is too narrow for the body it covers: the garment is ${have} cm round where the body is ${need} cm. Shorten it or widen the garment.`,
  },
  warningShort: {
    tight: (p, pct) => `${p} stretches by ${pct}%`,
    edgeOff: (p) => `one edge of ${p} is the wrong length`,
    seamOff: (l, mm) => `the edges of seam ${l} differ by ${mm} mm`,
    hemNarrow: (p, have, need) => `the hem of ${p} is too narrow: ${have} cm instead of ${need} cm`,
  },
  note: {
    snug: (p, pct) => `${p} is close-fitting: it stretches by ${pct}% at its tightest point. That is fine for a close-fitting garment; for more comfort add a dart or some ease.`,
    loose: (p, pct) => `${p} has fabric to spare (${pct}% more): fine for a toile.`,
    closureShort: (p, askedCm, openCm) => `The ${askedCm} cm zip does not all fit in the seam on ${p}: this size needs a ${openCm} cm zip.`,
  },
};
