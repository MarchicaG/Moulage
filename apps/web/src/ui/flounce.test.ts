import { afterAll, describe, expect, it } from 'vitest';
import type { PatternView, FlounceChip, FlounceProblem, FlounceView, SelectionView } from '../generated';
import { CENTRE_BACK } from '../generated';
import { catalog, setLanguage } from '../i18n';
import { hitOf } from '../input/tablePointer';
import { strings } from '../strings';
import { sewingStepText } from './readyLogic';
import { fitView } from '../input/tablePanZoom';
import { FIRST_FLOUNCE, heldFlounce, leftOutText, flounceGrip, gripRoom, flounceState, flounceTap, wavesOf } from './flounceLogic';

const edge = (curve: number, kind = 'free') => ({ curve, kind, hem: false });
/** The hem is line 1 in front and 2 behind; 3 the side seam, 4 a dart, the centre back sewn, 5 a fold. */
const pieces = [
  { id: 0, edges: [edge(1), edge(3, 'seam'), edge(4, 'dart'), edge(5, 'fold')] },
  { id: 1, edges: [edge(2), edge(3, 'seam'), edge(CENTRE_BACK, 'centreSeam')] },
];
const flounce = (over: Partial<FlounceView> = {}): FlounceView => ({ curve: 1, depthMm: 80, fullness: 2, askedFullness: 2, problem: null, label: 5, lenMm: 2400, rings: 3, pair: false, inSeam: false, ...over });
const table = (over: object = {}) => ({ pieces, ...over }) as unknown as PatternView;
const line = (id: number): SelectionView => ({ type: 'curve', id }) as SelectionView;
/** What the core says of the line selected before the tap. */
const chipOf = (curve: number, problem: FlounceProblem | null = null): FlounceChip => ({ curve, problem });
/** As the panel asks it: with a line the core would take, unless the test says otherwise. */
const stateOf = (pattern: PatternView | null, selection: SelectionView | null, chip = selection === null ? undefined : chipOf(selection.type === 'curve' ? selection.id : 'curve' in selection ? selection.curve : -1), place?: 'table' | 'lines') => flounceState(pattern, selection, chip, place);
const onHem = { flounces: [flounce()], flounceEdges: [{ band: 0, piece: 0, edge: 0 }, { band: 0, piece: 1, edge: 0 }] };

afterAll(() => setLanguage('it'));

describe('the switch of the flounce', () => {
  it('is offered on borders and seams, not on a dart or a fold', () => {
    for (const id of [1, 2, 3]) expect(stateOf(table(), line(id))).toMatchObject({ curve: id, on: false, disabled: false, size: '', help: strings.flounce.offer });
    expect(stateOf(table(), { type: 'centre', curve: CENTRE_BACK } as SelectionView)).toMatchObject({ on: false, seam: true });
    for (const id of [4, 5, 9]) expect(stateOf(table(), line(id))).toBeNull();
    expect(stateOf(table(), { type: 'edge', piece: 1, curve: 1 } as SelectionView)).toBeNull();
    expect(stateOf(table(), null)).toBeNull();
    expect(stateOf(null, line(1))).toBeNull();
  });

  it('is on for the whole border, with its two values in words', () => {
    for (const id of [1, 2]) expect(stateOf(table(onHem), line(id))).toMatchObject({ curve: 1, on: true, size: '8 cm · onde medie', help: strings.flounce.drag, tone: 'info' });
    expect(stateOf(table(onHem), line(1), undefined, 'lines')?.help).toBe(strings.flounce.onBody);
    // Fewer waves than asked: it says what to do.
    expect(stateOf(table({ flounces: [flounce({ depthMm: 50, fullness: 2.43, askedFullness: 3 })] }), line(1))).toMatchObject({ size: '5 cm · onde medie', help: strings.flounce.tight });
    expect([1.5, 1.8, 1.9, 2, 2.4, 2.5, 3].map(wavesOf)).toEqual(['few', 'few', 'medium', 'medium', 'medium', 'many', 'many']);
  });

  it('says why the core has none, for each reason, and can still be taken away', () => {
    const keys: Record<FlounceProblem, true> = { notClosed: true, sewn: true, opening: true, centre: true, band: true, facing: true, collar: true, cuff: true, buttons: true, openings: true, short: true, long: true, shape: true };
    for (const lang of ['it', 'en'] as const) {
      setLanguage(lang);
      expect(Object.keys(strings.flounce.problem).sort()).toEqual(Object.keys(keys).sort());
      for (const problem of Object.keys(keys) as FlounceProblem[]) {
        const state = stateOf(table({ flounces: [flounce({ problem, fullness: 0 })] }), line(1))!;
        expect(state).toMatchObject({ on: true, disabled: false, size: '', tone: 'warn', help: `${strings.flounce.problem[problem]} ${strings.flounce.without}` });
        expect(flounceTap(state, 7)[0]).toEqual({ type: 'setFlounce', curve: 1, flounce: null, gesture: 7 });
      }
    }
    setLanguage('it');
  });

  it('says before the tap what the core says of the line', () => {
    for (const why of ['centre', 'band', 'opening'] as const) {
      const state = stateOf(table(), line(3), chipOf(3, why))!;
      expect(state).toMatchObject({ on: false, disabled: true, tone: 'info', help: strings.flounce.problem[why] });
    }
    // Of another line, or of none that can have one: no switch.
    expect(stateOf(table(), line(3), chipOf(1))).toBeNull();
    expect(flounceState(table(), line(3), undefined)).toBeNull();
  });

  it('with one elsewhere it says which; one that does not hold gives way', () => {
    expect(stateOf(table(onHem), line(3))).toMatchObject({ on: false, disabled: true, help: strings.flounce.elsewhere.replace('{l}', 'F') });
    const state = stateOf(table({ flounces: [flounce({ problem: 'short' })] }), line(3))!;
    expect(state).toMatchObject({ on: false, disabled: false, instead: 1 });
    expect(flounceTap(state, 9)).toEqual([
      { type: 'setFlounce', curve: 1, flounce: null, gesture: 9 },
      { type: 'setFlounce', curve: 3, flounce: FIRST_FLOUNCE, gesture: 9 },
      { type: 'endGesture', gesture: 9 },
    ]);
  });
});

describe('the rings on the table', () => {
  // The grain runs from the outer edge in: here the outer edge is below.
  const ring = { kind: 'flounce', band: 0, part: 0, parts: 3, atMm: [100, 200], letterMm: [40, 10], heightMm: 80, grain: { offset: 0, count: 2 } };
  const at = (grain: number[], over: object = {}) => flounceGrip(table({ flounces: [flounce()], extras: [ring], ...over }), new Float32Array(grain));

  it('have their handles on the outer edge of the first, the waves to the right whichever way it lies', () => {
    expect(at([40, 80, 40, 20])).toEqual({ at: [140, 290], out: [0, 1], side: [1, -0] });
    const up = at([40, 20, 40, 80])!;
    expect(up.at).toEqual([140, 130]);
    expect(up.side[0]).toBe(1);
    expect(at([40, 80, 40, 20], { flounces: [flounce({ problem: 'short' })] })).toBeNull();
    expect(at([40, 80, 40, 20], { extras: [] })).toBeNull();
    expect(heldFlounce(table({ flounces: [flounce({ problem: 'short' })] }))).toBeNull();
  });

  it('the table leaves room for the handle of the waves at the right edge of the panel', () => {
    const grip = { at: [900, 100] as [number, number], out: [0, 1] as [number, number], side: [1, 0] as [number, number] };
    const insets = { top: 0, bottom: 0 };
    const end = (view: { scale: number; x: number }) => view.x + 900 * view.scale + 50 + 17;
    const plain = fitView([1000, 300], 630, 600, insets);
    expect(end(plain)).toBeLessThan(630);
    expect(gripRoom(grip, plain, 630)).toBe(0);
    const last = { ...grip, at: [980, 100] as [number, number] };
    const right = gripRoom(last, plain, 630);
    expect(right).toBeGreaterThan(0);
    const roomy = fitView([1000, 300], 630, 600, { ...insets, right });
    expect(roomy.x + 980 * roomy.scale + 67).toBeLessThanOrEqual(630);
    expect(roomy.x).toBeGreaterThan(0);
    expect(gripRoom(null, plain, 630)).toBe(0);
  });

  it('a handle is told from the pieces', () => {
    const el = (name: string) => ({ closest: () => ({ getAttribute: (a: string) => (a === 'data-flounce' ? name : null) }) }) as unknown as EventTarget;
    expect(hitOf(el('depth'))).toEqual({ target: { type: 'none' }, grab: true, flounce: 'depth' });
    expect(hitOf(el('waves')).flounce).toBe('waves');
  });
});

describe('the words around it', () => {
  it('worn without it, the pattern has it all the same', () => {
    expect(leftOutText({})).toBeNull();
    for (const lang of ['it', 'en'] as const) {
      setLanguage(lang);
      for (const why of ['tooLarge', 'notMeshed', 'crossing', 'tangled'] as const) expect(leftOutText({ flounceLeftOut: why })).toBe(`${catalog[lang].flounce.leftOut[why]} ${catalog[lang].flounce.inPattern}`);
    }
    setLanguage('it');
  });

  it('its step: sewn to a border, tacked inside a seam', () => {
    const step = (over?: Partial<FlounceView>) => sewingStepText({ kind: 'flounce', label: 5, count: 1 }, undefined, [], [], [], new Set(), [], flounce(over));
    expect(step()).toBe('Prepara il volant: unisci in fila i 3 anelli e fai l’orlo. Cucilo sul bordo: F con F');
    expect(step({ rings: 1, inSeam: true })).toBe('Prepara il volant: fai l’orlo. Imbastiscilo su un lato della cucitura, F con F: poi la cucitura lo chiude in mezzo');
    setLanguage('en');
    expect(step()).toBe('Prepare the flounce: join its 3 rings end to end and hem it. Sew it to the edge: F to F');
    expect(step({ inSeam: true })).toContain('Tack it to one side of the seam, F to F: the seam then closes over it');
    setLanguage('it');
  });
});
