import { describe, expect, it } from 'vitest';
import { CENTRE_BACK, CENTRE_FRONT, type EntryView, type PatternView } from '../generated';
import { buttonsLine, entryLine, tightEdges } from './entryLogic';

const entry = (over: Partial<EntryView>): EntryView => ({
  verdict: 'yes',
  silence: null,
  way: 'feet',
  side: null,
  at: 'waist',
  needMm: 962,
  haveMm: 704,
  shoulders: false,
  opened: false,
  ring: [],
  sectionY: null,
  oneShoulder: false,
  remedy: null,
  also: null,
  widen: [],
  widenZips: 0,
  ...over,
});
const letter = (l: number) => String.fromCharCode(65 + l);
const line = (over: Partial<EntryView>, closures: PatternView['closures'] = []) => entryLine({ entry: entry(over), closures }, letter);
const remedy: EntryView['remedy'] = {
  side: 'left',
  mm: 190,
  label: 2,
  parts: [
    { curve: 7, from: 'start', mm: null },
    { curve: 9, from: 'end', mm: 40 },
  ],
};

describe('ci si entra', () => {
  it('dice da dove ci si infila', () => {
    expect(line({})).toEqual({ tone: 'ok', text: 'Si infila dai piedi.', action: null });
    expect(line({ way: 'head' })?.text).toBe('Si infila dalla testa.');
    expect(line({ way: 'undone', side: 'back', at: null })?.text).toBe('Si apre tutto dietro.');
  });
  it('dice che cosa non passa, con le misure, e offre la cerniera', () => {
    expect(line({ verdict: 'no', remedy })).toMatchObject({
      tone: 'warn',
      text: 'Non passa dai fianchi: la vita è 70 cm, ne servono 96.',
      action: { curve: 7, text: 'Metti la cerniera', title: '19 cm, cucitura C' },
    });
    const zip = { curve: 9, problem: null } as unknown as NonNullable<PatternView['closures']>[number];
    expect(line({ verdict: 'no', remedy }, [zip])?.action?.text).toBe('Allunga la cerniera');
  });
  it('con un no la barra dice prima che non ci si entra, poi la misura e il rimedio', () => {
    expect(line({ verdict: 'no', remedy })?.first).toEqual({ head: 'Non ci si entra ancora: non passa dai fianchi', rest: 'La vita è 70 cm, ne servono 96.' });
    expect(line({ verdict: 'no', at: 'sleeve', needMm: 230, haveMm: 190 })?.first).toEqual({
      head: 'Non ci si entra ancora: non passa la mano',
      rest: 'La manica è 19 cm, ne servono 23. Una cerniera non basta: serve più larghezza.',
    });
    // Without a place the reason would repeat the start.
    expect(line({ verdict: 'no', at: null })?.first).toEqual({ head: 'Non ci si entra ancora', rest: 'Una cerniera non basta: serve più larghezza.' });
    expect(line({})?.first).toBeUndefined();
    expect(line({ verdict: 'just' })?.first).toBeUndefined();
  });
  it('dove una cerniera non basta lo dice, senza pulsante', () => {
    const s = line({ verdict: 'no', at: 'sleeve', needMm: 230, haveMm: 190 });
    expect(s).toMatchObject({ tone: 'warn', text: 'Non passa la mano: la manica è 19 cm, ne servono 23. Una cerniera non basta: serve più larghezza.', action: null });
  });
  it('dove ne servono due le mette tutte e due con un tocco', () => {
    const also: EntryView['also'] = { side: 'left', mm: 140, label: 0, parts: [{ curve: 3, from: 'start', mm: 140 }] };
    expect(line({ verdict: 'no', remedy, also })).toMatchObject({
      tone: 'warn',
      text: 'Non passa dai fianchi: la vita è 70 cm, ne servono 96. Servono due cerniere.',
      action: { curve: 7, text: 'Metti le cerniere', title: '19 cm, cucitura C, e 14 cm, cucitura A' },
    });
  });
  it('dove nessuna basta dice che cosa allargare e di quanto', () => {
    const widen: EntryView['widen'] = [
      { at: 'waist', mm: 221 },
      { at: 'bust', mm: 146.2 },
      { at: 'neckline', mm: 150 },
    ];
    expect(line({ verdict: 'no', widen: widen.slice(0, 1) })?.text).toMatch(/ Una cerniera non basta: allarga la vita di 23 cm\.$/);
    expect(line({ verdict: 'no', widen, widenZips: 2 })?.text).toMatch(/ Due cerniere bastano solo se allarghi la vita di 23 cm, il capo al seno di 15 cm e lo scollo di 15 cm\.$/);
  });
  it('il giusto e il jersey non sono un no', () => {
    expect(line({ verdict: 'just', haveMm: 970 })?.text).toBe('Si infila dai piedi. Passa con poco spazio: la vita è 97 cm, per i 96 cm che ci passano.');
    // Narrower than needed: "passa giusto: 93, ne servono 94" contradicted itself.
    expect(line({ verdict: 'just', haveMm: 930, needMm: 938 })?.text).toBe('Si infila dai piedi. È giusto ma si infila, perché il tessuto cede: la vita è 93 cm, per i 94 cm che ci passano.');
    expect(line({ verdict: 'just', opened: true, haveMm: 930, needMm: 938 })?.text).toContain('cede: da aperto, la vita è 93 cm');
    expect(line({ verdict: 'stretch', way: 'head', needMm: 920 })?.text).toBe('Dipende da quanto cede il tessuto: la vita è 70 cm, ne servono 92.');
  });
  it('se il numero è delle spalle le nomina', () => {
    const tight: Partial<EntryView> = { way: 'head', at: 'hips', needMm: 1016, haveMm: 953, shoulders: true };
    expect(line({ ...tight, verdict: 'just' })?.text).toBe('Si infila dalla testa. Passa un braccio alla volta: ai fianchi il capo è 95 cm, le spalle con le braccia ne misurano 102.');
    expect(line({ ...tight, verdict: 'no', remedy })?.text).toBe('Non passano le spalle: ai fianchi il capo è 95 cm, ne servono 102.');
  });
  it('dove il controllo tace, nessuna frase', () => {
    expect(line({ verdict: 'unknown', silence: 'unsure', way: null, at: null })).toBeNull();
    expect(line({ verdict: 'unknown', silence: 'unsure', way: null, at: null, remedy })).toEqual({
      tone: 'info',
      text: 'Potrebbe essere stretto da infilare: con una cerniera ci si entra di sicuro.',
      action: { curve: 7, text: 'Metti la cerniera', title: '19 cm, cucitura C' },
    });
    expect(entryLine(null, letter)).toBeNull();
    expect(entryLine({}, letter)).toBeNull();
  });
  it('accende il bordo stretto solo con un no, una volta per bordo', () => {
    const ring = [
      { piece: 1, edge: 0, mirrored: false },
      { piece: 2, edge: 3, mirrored: false },
      { piece: 1, edge: 0, mirrored: true },
    ];
    expect([...tightEdges({ entry: entry({ verdict: 'no', ring }) })]).toEqual([
      [1, [0]],
      [2, [3]],
    ]);
    expect(tightEdges({ entry: entry({ ring }) }).size).toBe(0);
  });
});

describe('i bottoni e le altre aperture', () => {
  it('dice che cosa hanno chiuso, e che Annulla lo rimette', () => {
    expect(buttonsLine(undefined, { curve: CENTRE_FRONT, sewn: true, zip: null })?.text).toBe('I bottoni bastano per infilarlo: il centro dietro ora è cucito. Annulla rimette tutto.');
    expect(buttonsLine([], { curve: CENTRE_FRONT, sewn: false, zip: 'centreBack' })).toEqual({
      tone: 'info',
      text: 'I bottoni bastano per infilarlo: la cerniera dietro, chiusa sotto il cinturino, è tolta e lì si cuce. Annulla rimette tutto.',
    });
  });
  it('dice quale apertura non serve più, o che i bottoni non bastano', () => {
    const said = (kind: 'open' | 'openNeeded' | 'zip' | 'zipShut') => buttonsLine([{ curve: CENTRE_BACK, place: 'centreBack', kind }], undefined)?.text;
    expect(said('open')).toBe('I bottoni bastano per infilarlo: il centro dietro è ancora aperto, senza chiusura: puoi cucirlo.');
    expect(said('zip')).toBe('I bottoni bastano per infilarlo: la cerniera dietro non serve più: puoi toglierla.');
    expect(said('openNeeded')).toBe('I bottoni non bastano per infilarlo, e il centro dietro resta aperto senza chiusura: lì serve una cerniera.');
    expect(buttonsLine([], undefined)).toBeNull();
    expect(buttonsLine(undefined, undefined)).toBeNull();
  });
});
