import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { afterEach, describe, expect, it } from 'vitest';
import { FakeClient } from '../core/fakeClient';
import { SHIRT, sampleShirt } from '../core/sampleShirt';
import type { CollarChip, CollarProblem, CollarView, Command, CuffProblem, CuffView, FacingView, PatternView, SelectionView } from '../generated';
import { CENTRE_BACK, CENTRE_FRONT, CUFF_DEFAULT_MM, FACING_DEFAULT_MM } from '../generated';
import { setLanguage } from '../i18n';
import { strings } from '../strings';
import { BandGesture, bandLabels, extraPaths } from './bandLogic';
import { CollarRowView } from './CollarRow';
import { collarState, cuffState, finishTap, zipTap } from './collarLogic';
import { createPathMemo } from './patternLogic';

afterEach(() => setLanguage('it'));

const edge = (curve: number, over: object = {}) => ({ curve, kind: 'free', hem: false, ...over });
/** The neckline is line 4 in front and 5 behind, 6 and 7 the end of the sleeve, 1 the hem. */
const pieces = [
  { id: 0, edges: [edge(4), edge(1, { hem: true })] },
  { id: 1, edges: [edge(5), edge(1, { hem: true })] },
  { id: 2, edges: [edge(6, { hem: true }), edge(7, { hem: true })] },
];
const table = (over: object = {}) => ({ pieces, faceable: [4, 5], collarable: [4, 5], cuffable: [6, 7], entry: { verdict: 'yes' }, ...over }) as unknown as PatternView;
const line = (id: number): SelectionView => ({ type: 'curve', id }) as SelectionView;
const collar = (over: Partial<CollarView> = {}): CollarView => ({ curve: 4, problem: null, labels: [3, 4], sewnMm: 420, lapMm: 15, ...over });
const facing = (over: Partial<FacingView> = {}): FacingView => ({ curve: 4, widthMm: 60, problem: null, label: 3, at: null, ringMm: 420, turned: false, ...over });
const cuff = (over: Partial<CuffView> = {}): CuffView => ({ curve: 6, heightMm: 60, lenMm: 290, opensMm: null, opensSeam: null, pair: true, problem: null, label: 5, ...over });
const chip = (over: Partial<CollarChip> = {}): CollarChip => ({ curve: 4, addsButtons: false, problem: null, zipMm: null, ...over });
const both = [{ band: 0, piece: 0, edge: 0 }, { band: 0, piece: 1, edge: 0 }];
const COLLAR: Record<CollarProblem, true> = { notNeckline: true, taken: true, notFront: true, closed: true, buttons: true, shutOut: true, wide: true, tight: true, short: true, flounce: true, shape: true };
const CUFF: Record<CuffProblem, true> = { notSleeve: true, taken: true, slit: true, flounce: true, noSeam: true, length: true };

describe('the finish of a neckline', () => {
  it('is not there while the core offers no collar, nor on another line', () => {
    expect(collarState(table({ collarable: undefined }), line(4))).toBeNull();
    for (const s of [line(1), line(6), null]) expect(collarState(table(), s, chip())).toBeNull();
    expect(collarState(null, line(4))).toBeNull();
    expect(cuffState(table({ cuffable: undefined }), line(6))).toBeNull();
    expect(cuffState(table(), line(4))).toBeNull();
  });

  it('is always one of three: bias, facing or collar', () => {
    expect(collarState(table(), line(4), chip())).toMatchObject({ chosen: 'bias', options: ['bias', 'facing', 'collar'], can: true, ahead: false, help: strings.collar.biasOn });
    expect(collarState(table({ facings: [facing()] }), line(4), chip())?.chosen).toBe('facing');
    // From any line of the neckline, also when the core offers it no longer.
    const on = table({ collarable: undefined, collars: [collar()], collarEdges: both });
    for (const id of [4, 5]) expect(collarState(on, line(id))).toMatchObject({ curve: 4, chosen: 'collar', help: strings.collar.buttoned, tone: 'info' });
    expect(collarState(table({ collars: [collar({ lapMm: 0 })] }), line(4))?.help).toBe(strings.collar.flush);
    expect(collarState(table({ faceable: undefined }), line(4), chip())?.options).toEqual(['bias', 'collar']);
  });

  it('says before the tap that the collar adds buttons', () => {
    setLanguage('en');
    expect(collarState(table(), line(4), chip({ addsButtons: true }))).toMatchObject({ ahead: true, help: 'A strip cut on the bias finishes the neckline. The collar adds buttons at the front.' });
    expect(collarState(table({ facings: [facing()] }), line(4), chip({ addsButtons: true }))?.help).toMatch(/^6 cm wide\. .* The collar adds buttons at the front\.$/);
    // What the core says of another line says nothing here, and without a word of it no tap goes.
    const silent = collarState(table(), line(4), chip({ curve: 1, addsButtons: true }))!;
    expect(silent).toMatchObject({ can: false, refused: null, help: strings.collar.biasOn });
    expect(finishTap(silent, 'collar', 1)).toEqual([]);
  });

  it('has a sentence of its own for every refusal, before the tap and after, in both languages', () => {
    for (const lang of ['it', 'en'] as const) {
      setLanguage(lang);
      expect(Object.keys(strings.collar.problem).sort()).toEqual(Object.keys(COLLAR).sort());
      expect(new Set(Object.values(strings.collar.problem)).size).toBe(Object.keys(COLLAR).length);
      for (const problem of Object.keys(COLLAR) as CollarProblem[]) {
        const before = collarState(table(), line(4), chip({ problem, addsButtons: true }))!;
        expect(before).toMatchObject({ chosen: 'bias', can: false, ahead: true, help: strings.collar.problem[problem] });
        expect(finishTap(before, 'collar', 1)).toEqual([]);
        // Beside a facing the sentence is that of the facing, and the reason is there to be asked for.
        expect(collarState(table({ facings: [facing()] }), line(4), chip({ problem }))).toMatchObject({ chosen: 'facing', refused: strings.collar.problem[problem], ahead: false });
        expect(collarState(table({ collars: [collar({ problem })] }), line(4))).toMatchObject({ chosen: 'collar', tone: 'warn', help: strings.collar.problem[problem] });
      }
    }
  });

  it('offers the zip only where the core says that it lets the wearer in', () => {
    const html = (state: ReturnType<typeof collarState>) => renderToStaticMarkup(createElement(CollarRowView, { state: state!, locked: false, onChoose: () => undefined, onZip: () => undefined }));
    for (const lang of ['it', 'en'] as const) {
      setLanguage(lang);
      const shut = collarState(table(), line(4), chip({ problem: 'shutOut', zipMm: 530 }))!;
      expect(shut).toMatchObject({ zip: true, can: false, ahead: true, help: `${strings.collar.problem.shutOut} ${strings.collar.zipHelp}` });
      expect(html(shut)).toContain('data-testid="collar-zip"');
      // What another finish takes away, said after it, leaves the button there.
      expect(html({ ...shut, help: `${shut.help} …` })).toContain('data-testid="collar-zip"');
      expect(zipTap(shut, 7)).toEqual([{ type: 'setFrontZip', curve: 4, gesture: 7 }, { type: 'endGesture', gesture: 7 }]);
      const none = collarState(table(), line(4), chip({ problem: 'shutOut' }))!;
      expect(none).toMatchObject({ zip: false, help: strings.collar.problem.shutOut });
      expect(html(none)).not.toContain('collar-zip');
      expect(zipTap(none, 7)).toEqual([]);
    }
  });

  it('greys a collar that cannot go, without taking the button away', () => {
    const html = (state: ReturnType<typeof collarState>) => renderToStaticMarkup(createElement(CollarRowView, { state: state!, locked: false, onChoose: () => undefined, onZip: () => undefined }));
    const button = (markup: string) => /<button[^>]*data-testid="finish-collar"[^>]*>/.exec(markup)?.[0] ?? '';
    expect(button(html(collarState(table(), line(4), chip({ problem: 'wide' }))))).toContain('aria-disabled="true"');
    expect(button(html(collarState(table(), line(4), chip())))).not.toContain('aria-disabled');
    expect(button(html(collarState(table({ collars: [collar()] }), line(4))))).not.toContain('aria-disabled');
  });

  it('changes in one gesture, with what it takes the place of', () => {
    const facingOff: Command = { type: 'edit', edit: { type: 'setFacing', curve: 4, mm: null }, gesture: 7 };
    const facingOn: Command = { type: 'edit', edit: { type: 'setFacing', curve: 4, mm: FACING_DEFAULT_MM }, gesture: 7 };
    const collarTo = (on: boolean): Command => ({ type: 'setCollar', curve: 4, on, gesture: 7 });
    const end: Command = { type: 'endGesture', gesture: 7 };
    const bias = collarState(table(), line(4), chip())!;
    const faced = collarState(table({ facings: [facing()] }), line(4), chip())!;
    const collared = collarState(table({ collars: [collar()] }), line(4))!;
    expect(finishTap(bias, 'collar', 7)).toEqual([collarTo(true), end]);
    expect(finishTap(bias, 'facing', 7)).toEqual([facingOn, end]);
    // What was chosen is the first edit: the step of Annulla is named after it ("Annulla: Colletto", not "Paramontura").
    expect(finishTap(faced, 'collar', 7)).toEqual([collarTo(true), facingOff, end]);
    // The core takes off what is there, and names the step after the strip.
    const biased: Command = { type: 'setBias', curve: 4, gesture: 7 };
    expect(finishTap(faced, 'bias', 7)).toEqual([biased, end]);
    expect(finishTap(collared, 'facing', 7)).toEqual([facingOn, collarTo(false), end]);
    expect(finishTap(collared, 'bias', 7)).toEqual([biased, end]);
    for (const [state, same] of [[bias, 'bias'], [faced, 'facing'], [collared, 'collar']] as const) expect(finishTap(state, same, 7)).toEqual([]);
  });

  it('shows the one that holds where a file has both, and a tap leaves neither behind', () => {
    const wins = collarState(table({ collars: [collar()], facings: [facing({ problem: 'collar' })] }), line(4))!;
    expect(wins).toMatchObject({ chosen: 'collar', tone: 'info' });
    expect(finishTap(wins, 'bias', 1).map((c) => c.type)).toEqual(['setBias', 'endGesture']);
    // The facing is in the document already: it only comes back.
    expect(finishTap(wins, 'facing', 1).map((c) => c.type)).toEqual(['setCollar', 'endGesture']);
    expect(collarState(table({ collars: [collar({ problem: 'closed' })], facings: [facing()] }), line(4))?.chosen).toBe('facing');
  });
});

describe('the cuff', () => {
  it('says where the sleeve ends, and whether it opens, in both languages', () => {
    const says = (over: Partial<CuffView>, mostMm = 100) => cuffState(table({ cuffs: [cuff(over)], cuffEdges: [{ band: 0, piece: 2, edge: 0 }, { band: 0, piece: 2, edge: 1 }] }), line(7), { curve: 6, mostMm })?.help;
    setLanguage('en');
    expect(cuffState(table(), line(6))).toEqual({ curve: 6, on: false, heightMm: CUFF_DEFAULT_MM, holds: false, disabled: false, help: 'A folded band sewn to the end of the sleeve. The sleeve still ends where you drew it.', tone: 'info' });
    expect(cuffState(table(), line(6), { curve: 6, mostMm: 100, problem: 'length' })).toMatchObject({ on: false, disabled: true, help: strings.cuff.problem.length });
    expect(cuffState(table(), line(6), { curve: 6, mostMm: null })).toMatchObject({ disabled: true, help: 'There is no room for a cuff here: it needs at least 6 cm between the end of the sleeve and the line above.' });
    expect(says({ heightMm: 45 })).toBe('Closed: the hand goes through. The sleeve still ends where you drew it.');
    expect(says({ heightMm: 45 }, 45)).toBe('Closed: the hand goes through. The sleeve still ends where you drew it. It goes no deeper: the sleeve above is too short.');
    expect(says({ opensMm: 80, opensSeam: 3 })).toBe('Opens 8 cm on seam D, 1 button on each sleeve. The sleeve still ends where you drew it.');
    expect(says({ opensMm: 80, pair: false })).toBe('Opens 8 cm on the seam, 1 button. The sleeve still ends where you drew it.');
    setLanguage('it');
    expect(says({ heightMm: 45 })).toBe('Chiuso: la mano passa. La manica finisce dove l\'hai disegnata.');
    expect(says({ heightMm: 45 }, 45)).toBe('Chiuso: la mano passa. La manica finisce dove l\'hai disegnata. Più alto non ci sta: sopra, la manica è troppo corta.');
    expect(says({ opensMm: 80, opensSeam: 3 })).toBe('Si apre di 8 cm sulla cucitura D, 1 bottone per manica. La manica finisce dove l\'hai disegnata.');
    expect(says({ opensMm: 80, pair: false })).toBe('Si apre di 8 cm sulla cucitura, 1 bottone. La manica finisce dove l\'hai disegnata.');
  });

  it('has a sentence of its own for every refusal, and can still be taken away', () => {
    for (const lang of ['it', 'en'] as const) {
      setLanguage(lang);
      expect(Object.keys(strings.cuff.problem).sort()).toEqual(Object.keys(CUFF).sort());
      expect(new Set(Object.values(strings.cuff.problem)).size).toBe(Object.keys(CUFF).length);
      for (const problem of Object.keys(CUFF) as CuffProblem[]) {
        expect(cuffState(table({ cuffs: [cuff({ problem })] }), line(6))).toMatchObject({ on: true, holds: false, tone: 'warn', help: strings.cuff.problem[problem] });
      }
    }
  });

  it('is dragged in one gesture', () => {
    const sent: Command[] = [];
    let id = 0;
    const g = new BandGesture(() => ++id, (c) => sent.push(c), 'setCuff');
    g.change(6, 65);
    g.change(6, 70);
    g.close();
    expect(sent).toEqual([
      { type: 'setCuff', curve: 6, mm: 65, gesture: 1 },
      { type: 'setCuff', curve: 6, mm: 70, gesture: 1 },
      { type: 'endGesture', gesture: 1 },
    ]);
  });
});

describe('on the table', () => {
  const shirt = () => {
    const client = new FakeClient();
    client.showMirrored(sampleShirt(), [[`1/${CENTRE_BACK}`, 'seam']]);
    client.offerCollar(SHIRT.neckline, { addsButtons: true });
    client.offerCuff(SHIRT.sleeveEnd);
    client.select(line(SHIRT.neckline));
    return client;
  };
  const now = (client: FakeClient) => {
    const { pattern, interaction } = client.getState()!;
    return { pattern, state: collarState(pattern, interaction.selection, interaction.collar)! };
  };

  it('the two pieces of the collar and the buttons are there at the first update', () => {
    const client = shirt();
    expect(now(client).state).toMatchObject({ chosen: 'bias', ahead: true });
    for (const c of finishTap(now(client).state, 'collar', client.beginGesture())) client.dispatch(c);
    const { pattern, state } = now(client);
    expect(state.chosen).toBe('collar');
    expect(pattern.laps?.length).toBeGreaterThan(0);
    const drawn = extraPaths(pattern, client.getPatternGeometry(), null);
    expect(drawn.map((x) => x.kind)).toEqual(['collarStand', 'collar']);
    // A tap on either selects the neckline, where the choice is.
    expect(drawn.map((x) => x.sewnTo)).toEqual([{ piece: 0, curve: SHIRT.neckline }, { piece: 0, curve: SHIRT.neckline }]);
    const paths = createPathMemo()(pattern, client.getPatternGeometry());
    const letters = bandLabels(pattern, paths, 1).filter((l) => l.key.startsWith('collar-'));
    // The neckline has the letter of the stand, on both pieces; the one between the two pieces of the collar is not on the garment.
    expect(letters.map((l) => l.letter)).toEqual([drawn[0]!.letter, drawn[0]!.letter]);
    for (const c of finishTap(state, 'bias', client.beginGesture())) client.dispatch(c);
    expect(now(client).pattern.extras).toEqual([]);
    // The buttons stay, so the next collar adds none.
    expect(now(client).state).toMatchObject({ chosen: 'bias', ahead: false });
  });

  it('the cuff is a strip sewn to the end of the sleeve; one that does not hold leaves no letter', () => {
    const client = shirt();
    client.dispatch({ type: 'setCuff', curve: SHIRT.sleeveEnd, mm: 60, gesture: 1 });
    const { pattern } = now(client);
    expect(extraPaths(pattern, client.getPatternGeometry(), null)).toMatchObject([{ kind: 'cuff', sewnTo: { piece: 2, curve: SHIRT.sleeveEnd } }]);
    const paths = createPathMemo()(pattern, client.getPatternGeometry());
    expect(bandLabels(pattern, paths, 1).map((l) => l.key.split('-')[0])).toEqual(['cuff']);
    expect(bandLabels({ ...pattern, cuffs: [{ ...pattern.cuffs![0]!, problem: 'noSeam' }] }, paths, 1)).toEqual([]);
  });

  it('the front of the sample is on the fold until it is buttoned', () => {
    expect(now(shirt()).pattern.pieces[0]!.edges[0]).toMatchObject({ centre: CENTRE_FRONT, kind: 'fold' });
  });
});
