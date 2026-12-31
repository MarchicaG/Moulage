import { describe, expect, it } from 'vitest';
import type { PatternView, PieceView, PrintMissing, PrintWarning, SewingStepView } from '../generated';
import { fabricLine, fabricMetres, missingText, readyState, sewingList, sizeMark, sizeSentence, sizesSummary, sizesWorthShowing } from './readyLogic';
import { strings } from '../strings';

const readyStrings = strings.ready;
const printStrings = strings.print;

const view = (id: number, name = ''): PieceView => ({ id, name, status: { type: 'ok' } }) as unknown as PieceView;
const names = [view(1, 'Davanti'), view(2, 'Dietro')];

const missing = (why: PrintMissing['why'], piece: number | null = null, curve: number | null = null) => ({ printable: false, missing: { why, piece, curve } });

describe('riga pronto', () => {
  it('dice pronto quando il core dice stampabile', () => {
    const s = readyState(names, { printable: true, missing: null });
    expect(s).toEqual({ tone: 'ok', text: 'Pronto per la stampa', target: null });
  });
  it('senza pezzi dice cosa manca; un tavolo in preparazione o non aperto aspetta', () => {
    const none = readyState([], missing({ type: 'blocked', why: { type: 'noPieces' } }));
    expect(none).toEqual({ tone: 'warn', text: 'Manca: un pezzo da stampare: creane uno in Pezzi', target: null });
    expect(readyState(names, missing({ type: 'preparing' }))).toEqual({ tone: 'wait', text: readyStrings.why.preparing, target: null });
    expect(readyState(names, missing({ type: 'notShown' })).tone).toBe('wait');
    expect(readyState(names, null).tone).toBe('wait');
  });
  it('un blocco della stampa nomina e seleziona il pezzo che dice il core', () => {
    const s = readyState(names, missing({ type: 'blocked', why: { type: 'tooLarge', piece: 2 } }, 2));
    expect(s.text).toBe('Manca: Dietro non entra in un foglio A0: scegli A4 da unire.');
    expect(s.target).toEqual({ piece: 2 });
  });
  it('un pezzo cucito con sé stesso dice perché e seleziona il bordo', () => {
    const why = { type: 'spreadRefused', curve: 21, piece: 1, why: 'selfSeam' } as const;
    const s = readyState(names, missing({ type: 'blocked', why }, 1, 21));
    expect(s.text).toMatch(/^Manca: Davanti – qui il pezzo è cucito con sé stesso/);
    expect(s.target).toEqual({ piece: 1, curve: 21 });
  });
  it('un orlo che non entra dice la frase del tavolo e seleziona la linea', () => {
    const s = readyState(names, missing({ type: 'blocked', why: { type: 'hemRefused', curve: 22, piece: 2 } }, 2, 22));
    expect(s.text).toMatch(/^Manca: Dietro – /);
    expect(s.target).toEqual({ piece: 2, curve: 22 });
  });
  it('una cucitura che non torna seleziona il bordo dato dal core', () => {
    const warning: PrintWarning = { type: 'seamOff', label: 2, pieces: [1, 2], diffMm: 3.2 };
    const s = readyState(names, missing({ type: 'warning', warning }, 1, 21));
    expect(s.tone).toBe('warn');
    expect(s.text).toBe('Manca: La cucitura C non torna: i due bordi differiscono di 3,2 mm. Sposta la linea o aggiungi una pince.');
    expect(s.target).toEqual({ piece: 1, curve: 21 });
  });
  it('un avviso di un pezzo seleziona il pezzo', () => {
    const s = readyState(names, missing({ type: 'warning', warning: { type: 'tight', piece: 2, pct: 14 } }, 2));
    expect(s.target).toEqual({ piece: 2 });
    expect(s.text).toContain('Dietro');
    expect(s.text).not.toContain('Dietro:');
  });
  it('ogni motivo ha la sua frase: mai "qualcosa da sistemare"', () => {
    const whys: PrintMissing['why'][] = [
      { type: 'notShown' },
      { type: 'preparing' },
      { type: 'blocked', why: { type: 'noPieces' } },
      { type: 'blocked', why: { type: 'suspended', piece: 1 } },
      { type: 'blocked', why: { type: 'notFlattened', piece: 1 } },
      { type: 'blocked', why: { type: 'notOnFold', piece: 1, why: 'twoFolds' } },
      { type: 'blocked', why: { type: 'tooManyPages' } },
      { type: 'warning', warning: { type: 'edgeOff', piece: 1 } },
    ];
    for (const why of whys) {
      const text = missingText({ why, piece: null, curve: null }, names);
      expect(text.length, why.type).toBeGreaterThan(10);
      expect(text).not.toContain('qualcosa da sistemare');
      expect(text).not.toContain('{');
    }
  });
});

describe('tela', () => {
  it('arrotonda in su ai 10 cm', () => {
    expect(fabricMetres(1234)).toBe('1,3');
    expect(fabricMetres(1300)).toBe('1,3');
    expect(fabricMetres(1300.0000004)).toBe('1,3');
    expect(fabricMetres(1301)).toBe('1,4');
    expect(fabricMetres(2200)).toBe('2,2');
    expect(fabricMetres(0)).toBe('0,1');
    // A whole metre as on the cover: "1 m", "2 m" (N5 of M5-2).
    expect(fabricMetres(1000)).toBe('1');
    expect(fabricMetres(1950)).toBe('2');
  });
  it('dice metri e altezza; un pezzo troppo largo viene nominato', () => {
    expect(fabricLine({ type: 'need', lengthMm: 1234, foldedMm: 1234, widthMm: 1400 }, names)).toEqual({ text: 'Ti serve 1,3 m di tela alta 140 cm, compreso un margine per il lavaggio.', piece: null });
    const wide = fabricLine({ type: 'tooWide', piece: 2, widthMm: 1400 }, names);
    expect(wide?.piece).toBe(2);
    expect(wide?.text).toBe('Dietro non entra nella tela alta 140 cm: dividi il pezzo con una linea o fallo più piccolo.');
    expect(fabricLine(null, names)).toBeNull();
  });
});

describe('ordine di cucitura', () => {
  it('usa le lettere del tavolo', () => {
    const steps: SewingStepView[] = [
      { kind: 'dart', label: 0, count: 2 },
      { kind: 'seam', label: 2, count: 2 },
      { kind: 'gathered', label: 4, count: 1 },
      { kind: 'close', label: 5, count: 1 },
      { kind: 'zip', label: 0, count: 0, closure: 0 },
      { kind: 'hem', label: 0, count: 0 },
    ];
    expect(sewingList(steps)).toEqual([
      'Chiudi le pince A e B',
      'Cuci C con C e D con D',
      'Cuci E con E arricciando',
      'Unisci le due metà: F con F',
      'Monta la cerniera',
      'Fai l’orlo',
    ]);
    expect(sewingList([{ kind: 'dart', label: 0, count: 1 }])).toEqual(['Chiudi la pince A']);
    expect(sewingList([{ kind: 'dart', label: 0, count: 4 }])[0]).toBe('Chiudi le pince A, B, C e D');
  });

  it('dice il cinturino, prima dell’orlo', () => {
    const steps: SewingStepView[] = [
      { kind: 'seam', label: 0, count: 2 },
      { kind: 'band', label: 7, count: 1 },
      { kind: 'hem', label: 0, count: 0 },
    ];
    expect(sewingList(steps)).toEqual(['Cuci A con A e B con B', 'Cuci il cinturino sul bordo: H con H', 'Fai l’orlo']);
  });

  it('dice i passi dei bordi senza un pezzo, come la copertina', () => {
    const steps: SewingStepView[] = [
      { kind: 'close', label: 1, count: 1, opening: { openMm: 226.4, totalMm: 226.4, whole: false, back: true } },
      { kind: 'zip', label: 0, count: 0 },
      { kind: 'openEdges', label: 0, count: 0, place: 'centreBack' },
      { kind: 'bias', label: 0, count: 0, bias: { neckline: true, top: false, armholes: 2 } },
      { kind: 'bias', label: 0, count: 0, bias: { neckline: false, top: false, armholes: 1 } },
      { kind: 'overlap', label: 0, count: 0, place: 'centreBack' },
      { kind: 'overlap', label: 0, count: 0 },
      { kind: 'waistStrip', label: 0, count: 0 },
    ];
    expect(sewingList(steps).slice(1)).toEqual([
      // The longest zip that fits, not the opening rounded.
      'Monta la cerniera di 22 cm al centro dietro',
      'Piega dentro i due bordi aperti del centro dietro e cucili, poi cuci dei gancetti per chiuderli',
      'Rifinisci lo scollo e i giri manica con le strisce in sbieco',
      'Rifinisci il giro manica con la striscia in sbieco',
      'Sovrapponi i due lati con i bottoni al centro dietro, centro su centro, sopra il destro di chi indossa il capo, e imbastiscili insieme dentro il margine: il cinturino passa sopra i bottoni e li prende come un pezzo solo',
      'Sovrapponi i due lati con i bottoni, centro su centro, sopra il destro di chi indossa il capo, e imbastiscili insieme dentro il margine: la cucitura che segue li prende come un pezzo solo',
      'Cuci la striscia del cinturino',
    ]);
  });

  it('dice i passi degli elastici: la coulisse in vita, l’orlo in fondo a maniche e gambe', () => {
    const at = (at: 'waist' | 'sleeve' | 'leg') => ({ at }) as NonNullable<PatternView['elastics']>[number];
    const steps: SewingStepView[] = [
      { kind: 'elastic', label: 7, count: 1, elastic: 0 },
      { kind: 'elastic', label: 0, count: 0, elastic: 1 },
      { kind: 'elastic', label: 0, count: 0, elastic: 2 },
    ];
    const said = sewingList(steps, undefined, undefined, undefined, undefined, undefined, undefined, [at('waist'), at('sleeve'), at('leg')]);
    expect(said).toEqual(['Prepara la coulisse e cucila sul bordo: H con H. Poi infilaci l’elastico', 'Fai l’orlo in fondo alla manica, con l’elastico dentro', 'Fai l’orlo in fondo alla gamba, con l’elastico dentro']);
  });

  it('dice l’apertura per infilare il capo, letta dal core (D116, N1 e N4 di M5-2)', () => {
    // The zip of the centre the core opens by itself takes the length and the place of the opening.
    const opening = { openMm: 540, totalMm: 540, whole: false, back: true };
    expect(sewingList([{ kind: 'close', label: 8, count: 1, opening }, { kind: 'zip', label: 0, count: 0 }])[1]).toBe('Monta la cerniera di 54 cm al centro dietro');
    expect(sewingList([{ kind: 'close', label: 1, count: 1, opening: { openMm: 226.4, totalMm: 226.4, whole: false, back: true } }])).toEqual([
      'Unisci le due metà: cuci B con B dal basso fino al segno dell’apertura, a 23 cm dalla cima di questa cucitura; più su il centro dietro resta aperto per infilare il capo: lì va la cerniera',
    ]);
    // A dress: the back of the bodice all open, the back of the skirt open above the mark. The first step says the
    // opening whole, the second only what is open of its own seam, never more than the seam.
    expect(
      sewingList([
        { kind: 'close', label: 8, count: 1, opening: { openMm: 336.6, totalMm: 545.4, whole: true, back: true } },
        { kind: 'close', label: 14, count: 1, opening: { openMm: 208.8, totalMm: 545.4, whole: false, back: true } },
      ]),
    ).toEqual([
      'Il centro dietro resta aperto dal bordo finito in alto del capo fino al segno dell’apertura (55 cm in tutto), per infilare il capo: lì va la cerniera. Non cucire I',
      'Unisci le due metà: cuci O con O dal basso fino al segno dell’apertura, a 21 cm dalla cima di questa cucitura, non dall’alto del capo; più su fa parte dell’apertura detta prima',
    ]);
    expect(sewingList([{ kind: 'close', label: 0, count: 1, opening: { openMm: 300, totalMm: 300, whole: true, back: false } }])).toEqual([
      'Il centro davanti (A) non si cuce: resta aperto per infilare il capo, lì va la chiusura',
    ]);
    // Two seams all above the hips: no mark, the closure goes there.
    expect(
      sewingList([
        { kind: 'close', label: 0, count: 1, opening: { openMm: 100, totalMm: 250, whole: true, back: true } },
        { kind: 'close', label: 1, count: 1, opening: { openMm: 150, totalMm: 250, whole: true, back: true } },
      ]),
    ).toEqual(['Il centro dietro resta aperto per infilare il capo: lì va la chiusura. Non cucire A', 'Non cucire B: fa parte dell’apertura detta prima']);
  });
});

describe('punto sulle taglie', () => {
  const sizes = {
    running: true,
    checks: [
      { size: 38, state: 'ok' as const, worstSeamMm: 0.2, seamOff: false },
      { size: 50, state: 'warn' as const, worstSeamMm: 4, seamOff: true },
      { size: 52, state: 'blocked' as const, worstSeamMm: 0, seamOff: false },
    ],
  };
  it('un segno per stato, attesa per quelle che mancano', () => {
    expect(sizeMark(sizes, 38)).toBe('ok');
    expect(sizeMark(sizes, 50)).toBe('warn');
    expect(sizeMark(sizes, 52)).toBe('blocked');
    expect(sizeMark(sizes, 54)).toBe('wait');
    expect(sizeMark({ ...sizes, running: false }, 54)).toBe('none');
    expect(sizeMark(null, 44)).toBe('none');
  });
  it('testo accessibile', () => {
    expect(sizeSentence(sizes, 50)).toBe('alla 50 una cucitura non torna');
    expect(sizeSentence(sizes, 52)).toBe('alla 52 il capo non si può stampare');
    expect(sizeSentence(sizes, 38)).toBe('');
    expect(sizeSentence(sizes, 54)).toBe('alla 54 sto controllando');
    // The core says which warning it is (m9 of M5-1): a seam a hair off is no "cucitura", a seam flagged is one.
    const other = { running: false, checks: [{ size: 46, state: 'warn' as const, worstSeamMm: 4, seamOff: false }] };
    expect(sizeSentence(other, 46)).toBe('alla 46 c’è un avviso sul capo, scritto in Cartamodello');
    const flagged = { running: false, checks: [{ size: 46, state: 'warn' as const, worstSeamMm: 0.5, seamOff: true }] };
    expect(sizeSentence(flagged, 46)).toBe('alla 46 una cucitura non torna');
  });
  it('riassunto sotto le pastiglie', () => {
    expect(sizesSummary(sizes)).toBe('Alla 50 una cucitura non torna (e alla 52).');
    expect(sizesSummary({ checks: [sizes.checks[0]!] })).toBe('');
    expect(sizesSummary({ checks: [sizes.checks[1]!] })).toBe('Alla 50 una cucitura non torna.');
    const all = [38, 40, 42].map((size) => ({ ...sizes.checks[1]!, size }));
    expect(sizesSummary({ checks: all })).toBe('In tutte le taglie una cucitura non torna.');
    expect(sizesSummary({ checks: [...all, { ...sizes.checks[0]!, size: 44 }] })).toBe('Alla 38 una cucitura non torna (e alla 40, 42).');
  });
});

import { apartFrom, chosenSizes, extrasThatGo, sizeChoosable, sizesRefusalText, toggleExtra } from './printLogic';

describe('altre taglie sullo stesso foglio', () => {
  it('la taglia corrente è sempre dentro e non si toglie', () => {
    expect(chosenSizes(44, [])).toEqual([44]);
    expect(chosenSizes(44, [46, 42])).toEqual([42, 44, 46]);
    expect(toggleExtra([], 44, 44)).toEqual([]);
    expect(toggleExtra([], 46, 44)).toEqual([46]);
    expect(toggleExtra([46], 42, 44)).toEqual([42, 46]);
    expect(toggleExtra([42, 46], 42, 44)).toEqual([46]);
    expect(chosenSizes(null, [])).toEqual([]);
  });
  it('le taglie con avviso o ferme non si scelgono, quelle senza risposta sì', () => {
    const checks = [
      { size: 42, state: 'ok' as const, worstSeamMm: 0, seamOff: false },
      { size: 50, state: 'warn' as const, worstSeamMm: 3, seamOff: true },
      { size: 52, state: 'blocked' as const, worstSeamMm: 0, seamOff: false },
    ];
    expect(sizeChoosable({ checks }, 42)).toBe(true);
    expect(sizeChoosable({ checks }, 50)).toBe(false);
    expect(sizeChoosable({ checks }, 52)).toBe(false);
    expect(sizeChoosable({ checks }, 54)).toBe(true);
    expect(sizeChoosable(null, 54)).toBe(true);
  });
  it('una taglia con altri pezzi non si offre insieme a quelle scelte', () => {
    const checks = [
      { size: 42, state: 'ok' as const, worstSeamMm: 0, seamOff: false },
      { size: 44, state: 'ok' as const, worstSeamMm: 0, seamOff: false, apart: [54] },
      { size: 54, state: 'ok' as const, worstSeamMm: 0, seamOff: false, apart: [44] },
    ];
    expect(sizeChoosable({ checks }, 54)).toBe(true);
    expect(sizeChoosable({ checks }, 54, [42])).toBe(true);
    expect(sizeChoosable({ checks }, 54, [42, 44])).toBe(false);
    expect(apartFrom({ checks }, 54, [42, 44])).toBe(44);
    expect(extrasThatGo({ checks }, [44, 54], 42)).toEqual([44]);
    expect(extrasThatGo({ checks }, [42, 54], 44)).toEqual([42]);
  });
  it('una frase per ogni motivo di rifiuto, con la taglia', () => {
    const p = names;
    expect(sizesRefusalText({ type: 'unknownSize', size: 41 }, p)).toBe('La 41 non è una delle taglie della tabella.');
    expect(sizesRefusalText({ type: 'blocked', size: 50, why: { type: 'tooLarge', piece: 2 } }, p)).toBe(
      'La 50 non si può stampare: Dietro non entra in un foglio A0: scegli A4 da unire.',
    );
    expect(sizesRefusalText({ type: 'warning', size: 50, warning: { type: 'seamOff', label: 2, pieces: [1, 2], diffMm: 3.2 } as never }, p)).toMatch(/^La 50 ha un avviso: La cucitura C non torna/);
    expect(sizesRefusalText({ type: 'structure', size: 44, with: 46, piece: null, goes: [40, 42] }, p)).toBe(
      'Alla 44 i pezzi non sono gli stessi della 46: di solito una linea ne raggiunge un’altra a una taglia e si ferma prima all’altra. Con la 44 puoi stampare la 40 e la 42.',
    );
    expect(sizesRefusalText({ type: 'structure', size: 48, with: 54, piece: 2, goes: [] }, p)).toBe(
      'Alla 48 i bordi di Dietro non sono gli stessi della 54. Stampa la 48 da sola.',
    );
    expect(sizesRefusalText({ type: 'paper', why: { type: 'tooManyPages' } }, p)).toBe('Servirebbero troppi fogli: scegli A0 o riduci il capo.');
    expect(Object.keys(printStrings.nested.refusal).sort()).toEqual(['blocked', 'paper', 'unknownSize', 'warning']);
  });
});

describe('taglie senza pezzi', () => {
  const bad = { running: false, checks: [{ size: 38, state: 'blocked' as const, worstSeamMm: 0, seamOff: false }] };
  it('con il documento vuoto niente segni né frase, con i pezzi tutto come prima', () => {
    const none = sizesWorthShowing(bad, 0);
    expect(sizeMark(none, 38)).toBe('none');
    expect(sizesSummary(none)).toBe('');
    expect(sizesSummary(sizesWorthShowing(bad, 2))).not.toBe('');
  });
});

describe('le cuciture della cerniera', () => {
  it('lasciano aperto il suo tratto, come nel PDF', () => {
    const closures = [{ place: 'left', labelCm: 18 }] as never;
    const edges = [{ closure: 0, label: 1, openMm: [0, 100] }, { closure: 0, label: 2, openMm: null }] as never;
    expect(sewingList([{ kind: 'seam', label: 1, count: 1 }, { kind: 'seam', label: 2, count: 1 }], closures, [], [], undefined, edges)).toEqual([
      'Cuci B con B; a sinistra lascia aperto il tratto della cerniera',
      'Cuci C con C',
    ]);
    expect(sewingList([{ kind: 'seam', label: 1, count: 2 }], closures, [], [], undefined, edges)).toEqual(['Cuci B con B e C con C; in B a sinistra lascia aperto il tratto della cerniera']);
  });
});
