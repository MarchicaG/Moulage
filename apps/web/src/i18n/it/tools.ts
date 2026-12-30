/** The tools of the edge selected. */
export const tools = {
  more: (n: number) => `Altro · ${n}`,
  moreLabel: (n: number) => (n === 1 ? 'Altro: un’altra possibilità per questa linea' : `Altro: altre ${n} possibilità per questa linea`),
  less: 'Meno',
};
