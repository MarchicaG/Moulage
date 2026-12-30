/** The pieces. */
export const pieces = {
  piecesTitle: 'Pezzi',
  piecesHint: 'Tocca una zona chiusa dalle linee',
  pieceDefaultName: 'Pezzo',
  pieceName: 'Nome del pezzo',
  deletePiece: 'Elimina pezzo',
  pieceArea: 'cm²',
  pieceStatus: {
    ok: '',
    waiting: 'Sto preparando il pezzo…',
    notWearable: 'Questa zona comprende parti che non si vestono, come la testa: restringila con altre linee.',
    notDisk:
      'Questa zona non si può stendere in un pezzo solo: o gira tutto intorno al corpo, o ha un’altra zona chiusa al suo interno. Aggiungi una linea che vada da un bordo all’altro (o dal bordo alla zona interna) per aprirla.',
    /** `{other}` is the name of the piece that already covers the zone. */
    twin: 'Questa zona è già presa da {other}: aggiungi una linea che le separi.',
  },
};
