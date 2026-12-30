/** The guided garments: the sentence of each step, 90 characters at most with its counter ("3 di 11 · "). */
export const recipes = {
  skirt: {
    size: 'Scegli la tua taglia, poi tocca Linee in alto.',
    waist: 'Tocca la vita sul corpo e scegli Ricalca.',
    hips: 'Tocca la linea dei fianchi e scegli Ricalca.',
    side: 'Scegli Sinistra (sul telefono in ⋯), tocca la linea sul fianco e scegli Ricalca.',
    front: 'Scegli Davanti (sul telefono in ⋯), poi tocca il corpo tra vita e fianchi.',
    back: 'Scegli Dietro (sul telefono in ⋯), poi tocca il dietro tra vita e fianchi.',
    hem: 'Sul cartamodello, trascina giù il tondo sotto un pezzo per allungare la gonna.',
    centre: 'Sul Pezzo 2, il dietro, tocca il bordo «piega» e scegli Cucitura.',
    zip: 'Sullo stesso bordo del Pezzo 2 accendi Cerniera: la gonna si apre lì.',
    waistband: 'Tocca la vita, il bordo in alto di un pezzo, e accendi Cinturino.',
    print: 'Tocca Stampa, scegli A4 o A0 e scarica il PDF.',
  },
  /** The unit of `guide.doneIn`. */
  minutes: (n: number): string => (n === 1 ? 'minuto' : 'minuti'),
};
