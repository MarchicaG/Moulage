import { afterEach, describe, expect, it } from 'vitest';
import { FakeClient } from '../core/fakeClient';
import { sampleShirt } from '../core/sampleShirt';
import { CENTRE_BACK } from '../generated';
import type { Command, ElasticChip, ElasticProblem, ElasticView, FlounceChip, Lost, PatternView, SelectionView } from '../generated';
import { setLanguage } from '../i18n';
import { strings } from '../strings';
import { BandGesture, bandLabels, bandState } from './bandLogic';
import { cuffState } from './collarLogic';
import { asksMirror, elasticOn, elasticRemedy, elasticState, elasticWidth } from './elasticLogic';
import { bandTap, facingState, inOneStep } from './facingLogic';
import { flounceState } from './flounceLogic';
import { offPattern, withLoss, withOffLoss } from './lossLogic';
import { createPathMemo } from './patternLogic';
import { firstTools, toolsOf } from './toolPlan';

afterEach(() => setLanguage('it'));

const edge = (curve: number, over: object = {}) => ({ curve, kind: 'free', hem: false, spread: 1, asked: null, gathered: false, ...over });
/** The waist is line 1 in front and 2 behind, 6 the end of the sleeve, 7 that of the leg. */
const pieces = [{ id: 0, edges: [edge(1), edge(6, { hem: true })] }, { id: 1, edges: [edge(2), edge(7, { hem: true })] }];
const table = (over: object = {}) => ({ pieces, waist: [1, 2], faceable: [1, 2], cuffable: [6], entry: { verdict: 'yes', ring: [] }, ...over }) as unknown as PatternView;
const line = (id: number): SelectionView => ({ type: 'curve', id }) as SelectionView;
const chip = (over: Partial<ElasticChip> = {}): ElasticChip => ({ curve: 1, at: 'waist', minMm: 15, mostMm: 50, problem: null, ...over });
const view = (over: Partial<ElasticView> = {}): ElasticView => ({ curve: 1, widthMm: 25, at: 'waist', problem: null, ringMm: 1020, wornMm: 721, cutMm: 675, stretchMm: 980, ratio: 1.415, pair: false, darts: false, label: 3, ...over });
const both = [{ band: 0, piece: 0, edge: 0 }, { band: 0, piece: 1, edge: 0 }];
const held = (over: Partial<ElasticView> = {}, more: object = {}) => table({ elastics: [view(over)], elasticEdges: both, ...more });
const none: Lost = { zip: false, fly: false, slit: false, pocket: false, band: false, facing: false, flounce: false, collar: false, cuff: false, elastic: false, buttons: false, open: false };

describe('l’elastico, a parole', () => {
  it('non si offre dove il core non lo nomina', () => {
    expect(elasticState(table(), line(1), undefined)).toBeNull();
    expect(elasticState(table(), null, chip())).toBeNull();
  });

  it('prima del tocco dice che si infila, e che cosa toglie', () => {
    const off = elasticState(table(), line(2), chip({ curve: 2 }))!;
    expect(off).toMatchObject({ curve: 2, on: false, disabled: false, heightMm: 25, holds: false, tone: 'info' });
    expect(withLoss(off, { ...none, zip: true })).toMatchObject({ tone: 'warn', help: 'Vita con elastico: si infila, senza cerniera. Toglie la cerniera dal cartamodello. «Annulla» rimette tutto.' });
    setLanguage('en');
    expect(withLoss(elasticState(table(), line(1), chip())!, { ...none, zip: true }).help).toBe('Elastic waist: you step into it, with no zip. Takes the zip off the pattern. “Undo” puts everything back.');
  });

  it('dopo dice quanto si apre e a quanto torna, dal bordo intero', () => {
    for (const curve of [1, 2]) expect(elasticState(held(), line(curve), chip())).toMatchObject({ curve: 1, on: true, holds: true, range: { min: 15, max: 50 }, help: 'La vita si apre a 102 cm per far passare i fianchi; l’elastico la riporta a 72.' });
    setLanguage('en');
    const says = (over: Partial<ElasticView>, at: ElasticChip['at'] = 'waist') => elasticState(held({ at, ...over }), line(1), chip({ at }))!.help;
    expect(says({})).toBe('The waist opens to 102 cm to let the hips through; the elastic brings it back to 72.');
    expect(says({ ringMm: 227, wornMm: 185, pair: true }, 'sleeve')).toBe('Each sleeve opens to 23 cm to let the hand through; the elastic brings it back to 19.');
    expect(says({ ringMm: 350, wornMm: 300 }, 'leg')).toBe('The leg opens to 35 cm to let the foot through; the elastic brings it back to 30.');
    // Wide enough as it was drawn: it does not "open to 102 and come back to 102".
    expect(says({ ringMm: 1020, wornMm: 1020 })).toBe('The waist is already 102 cm around and lets the hips through: it opens no further, and the elastic gathers nothing.');
    expect(says({ darts: true })).toMatch(/ You can delete the darts\.$/);
  });

  it('acceso, dice che cosa se ne va con lui', () => {
    const on = elasticState(held(), line(1), chip())!;
    expect(withOffLoss(on, undefined)).toBe(on);
    expect(withOffLoss(on, { ...none, flounce: true })).toMatchObject({ on: true, tone: 'warn', help: 'La vita si apre a 102 cm per far passare i fianchi; l’elastico la riporta a 72. Spegnerlo toglie anche il volant dal cartamodello.' });
    setLanguage('en');
    expect(withOffLoss(on, { ...none, flounce: true }).help).toMatch(/ Turning it off also takes the flounce off the pattern\.$/);
  });

  it('su mezzo capo, a Specchio spento, dice di accenderlo; mai altrove', () => {
    const at = (curve: number) => ({ type: 'edge', piece: 0, curve }) as SelectionView;
    const half = table({ waist: undefined, entry: { verdict: 'unknown', silence: 'shape', ring: [] } });
    expect(asksMirror(half, false, at(1))).toBe(true);
    expect(asksMirror(half, true, at(1))).toBe(false);
    expect(asksMirror(half, false, at(6))).toBe(false);
    expect(asksMirror(table({ entry: { silence: null } }), false, at(1))).toBe(false);
    expect(asksMirror(half, false, null)).toBe(false);
  });

  it('ai fondi mette il più stretto, in vita quello di sempre; si dice in millimetri', () => {
    expect(elasticState(table(), line(6), chip({ curve: 6, at: 'sleeve', minMm: 10, mostMm: 20 }))).toMatchObject({ heightMm: 10, range: { min: 10, max: 20 } });
    expect(elasticWidth(25)).toBe('25 mm');
  });

  it('un tocco ripreso resta spento e dice perché, con parole sue in ogni lingua', () => {
    const why: Record<ElasticProblem, true> = { notHere: true, taken: true, opening: true, noRoom: true, length: true };
    for (const lang of ['it', 'en'] as const) {
      setLanguage(lang);
      for (const problem of Object.keys(why) as ElasticProblem[]) {
        expect(elasticState(table(), line(1), chip({ problem }))).toMatchObject({ on: false, disabled: true, help: strings.elastic.problem[problem], tone: 'warn' });
        expect(elasticState(held({ problem }), line(1), chip())).toMatchObject({ on: true, holds: false, help: strings.elastic.problem[problem], tone: 'warn' });
      }
    }
    expect(offPattern(held({ problem: 'opening' }))).toBe('The elastic is not on the pattern now. A zip, a slit or buttons reach this edge: with elastic you get in without them.');
  });

  it('un trascinamento della larghezza è un gesto solo', () => {
    const sent: Command[] = [];
    let g = 0;
    const gesture = new BandGesture(() => ++g, (c) => sent.push(c), 'setElastic');
    for (const mm of [30, 35]) gesture.change(1, mm);
    gesture.close();
    expect(sent).toEqual([{ type: 'setElastic', curve: 1, mm: 30, gesture: 1 }, { type: 'setElastic', curve: 1, mm: 35, gesture: 1 }, { type: 'endGesture', gesture: 1 }]);
  });
});

describe('l’elastico e il resto dello stesso bordo', () => {
  it('cinturino, paramontura e polsino ne prendono il posto, e lo dicono', () => {
    expect(bandState(held(), line(2))).toMatchObject({ on: false, help: 'Una fascia dritta cucita sulla vita. Prende il posto dell’elastico.' });
    expect(facingState(held(), line(1))?.help).toMatch(/^Prende il posto dell’elastico\./);
    const sleeve = table({ elastics: [view({ curve: 6, at: 'sleeve' })], elasticEdges: [{ band: 0, piece: 0, edge: 1 }] });
    expect(cuffState(sleeve, line(6))).toMatchObject({ on: false, disabled: false, help: 'Una fascia piegata cucita sul fondo della manica. Prende il posto dell’elastico.' });
    // In one step: the elastic goes first.
    const sent: Command[] = [];
    inOneStep(() => 7, (c) => sent.push(c), bandTap(bandState(held(), line(2))!, null), elasticOn(held(), 2));
    expect(sent.map((c) => c.type)).toEqual(['setElastic', 'edit', 'endGesture']);
    expect(sent[0]).toEqual({ type: 'setElastic', curve: 1, mm: null, gesture: 7 });
  });

  it('nessun rifiuto lo chiama cinturino', () => {
    const band = { curve: 1, heightMm: 40, problem: 'taken', label: 0 };
    expect(bandState(held({}, { bands: [band] }), line(1))).toMatchObject({ on: false });
    const flounce = { curve: 1, problem: 'band' } as FlounceChip;
    expect(flounceState(held(), line(1), flounce)).toMatchObject({ disabled: true, help: strings.elastic.here });
    expect(flounceState(table(), line(1), flounce)?.help).toBe(strings.flounce.problem.band);
    expect(offPattern(held({}, { bands: [band] }))).toBe(`${strings.losses.off.band} ${strings.elastic.here}`);
    expect(offPattern(held({}, { facings: [{ curve: 1, problem: 'band' }] }))).toBe(`${strings.losses.off.facing} ${strings.elastic.here}`);
  });

  it('in vita i primi due sono cinturino ed elastico; acceso, resta da solo col suo cursore', () => {
    const now = { mode: 'pattern', selection: line(1), elastic: chip() } as unknown as Parameters<typeof toolsOf>[1];
    expect(firstTools(toolsOf(table(), now, 'table', false))).toEqual(['band', 'elastic']);
    expect(firstTools(toolsOf(held(), now, 'table', false))).toEqual(['elastic']);
    const end = { mode: 'pattern', selection: line(6), elastic: chip({ curve: 6, at: 'sleeve' }) } as unknown as Parameters<typeof toolsOf>[1];
    expect(firstTools(toolsOf(table({ faceable: [6] }), end, 'table', false))).toEqual(['cuff', 'elastic']);
  });

  it('la sua lettera sta in vita, non in un orlo dove non c’è coulisse', () => {
    const client = new FakeClient();
    client.showMirrored(sampleShirt(), [[`1/${CENTRE_BACK}`, 'seam']]);
    const pattern = client.getState()!.pattern!;
    const paths = createPathMemo()(pattern, client.getPatternGeometry());
    const labels = (at: ElasticView['at']) => bandLabels({ ...pattern, elastics: [view({ at })], elasticEdges: both }, paths, 1).filter((l) => l.key.startsWith('elastic-')).length;
    expect(labels('sleeve')).toBe(0);
    expect(labels('waist')).toBe(2);
  });
});

describe('il rimedio quando non ci si entra', () => {
  const shut = (over: object = {}, entry: object = {}) => table({ entry: { verdict: 'no', at: 'waist', ring: [{ piece: 0, edge: 0 }, { piece: 1, edge: 0 }], ...entry }, ...over });

  it('l’elastico sta accanto alla cerniera solo se è la vita a fermare', () => {
    expect(elasticRemedy(shut(), null)).toEqual({ piece: 0, curve: 1, mm: 25, ask: false });
    expect(elasticRemedy(shut({}, { verdict: 'yes' }), null)).toBeNull();
    expect(elasticRemedy(shut({}, { at: 'hips' }), null)).toBeNull();
    // A waist inside a dress is no border.
    expect(elasticRemedy(shut({}, { ring: [] }), null)).toBeNull();
    expect(elasticRemedy(shut({ waist: [] }), null)).toBeNull();
    expect(elasticRemedy(shut({ elastics: [view({ problem: 'noRoom' })], elasticEdges: both }), null)).toBeNull();
  });

  it('se il capo ha qualcosa da perdere si sceglie prima il bordo, dove è detto', () => {
    const zip = { closures: [{ curve: CENTRE_BACK, problem: null }] };
    expect(elasticRemedy(shut(zip), null)?.ask).toBe(true);
    expect(elasticRemedy(shut(zip), line(9))?.ask).toBe(true);
    expect(elasticRemedy(shut(zip), line(2))?.ask).toBe(false);
  });
});
