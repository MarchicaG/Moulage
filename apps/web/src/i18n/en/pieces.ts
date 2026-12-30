import type { pieces as it } from '../it/pieces';

/** The pieces. */
export const pieces: typeof it = {
  piecesTitle: 'Pieces',
  piecesHint: 'Tap an area closed by the lines',
  pieceDefaultName: 'Piece',
  pieceName: 'Name of the piece',
  deletePiece: 'Delete piece',
  pieceArea: 'cm²',
  pieceStatus: {
    ok: '',
    waiting: 'Preparing the piece…',
    notWearable: 'This area takes in parts a garment does not cover, such as the head: make it smaller with more lines.',
    notDisk:
      'This area cannot be laid flat as one piece: either it goes all the way round the body, or it has another closed area inside it. To open it, add a line from one edge to the other (or from the edge to the inner area).',
    twin: 'This area already belongs to {other}: add a line to separate them.',
  },
};
