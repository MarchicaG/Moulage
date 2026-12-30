import { createElement, type ComponentType } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { FakeClient } from '../core/fakeClient';
import { CoreProvider } from '../core/react';
import type { Event } from '../generated';
import { CENTRE_FRONT } from '../generated';
import { strings } from '../strings';
import { MirrorSwitch } from './LinesBar';
import { PatternPiece } from './PatternPiece';
import { LegendList, PatternTable } from './PatternTable';
import { PiecesBar } from './PiecesBar';
import { buildPiecePaths, centreChoice, edgeReadout, foldEdgeToFix, foldLabelOf, refusalSentence, statusLine } from './patternLogic';
import { refusalText as printRefusal, selectEdge } from './printLogic';

const printStrings = strings.print;

const html = (client: FakeClient, node: ComponentType = PatternTable): string =>
  renderToStaticMarkup(createElement(CoreProvider, { client, children: createElement(node) }));

const mirrored = (): FakeClient => {
  const c = new FakeClient();
  c.showMirroredSampleTable();
  c.dispatch({ type: 'setMode', mode: 'pattern' });
  return c;
};

describe('the switch of the mirror', () => {
  const lines = (): FakeClient => {
    const c = new FakeClient();
    c.showMirroredSampleTable();
    c.dispatch({ type: 'setMode', mode: 'lines' });
    return c;
  };
  it('is only in Linee, says what it does, and follows the state of the core', () => {
    const c = lines();
    const on = html(c, MirrorSwitch);
    expect(on).toMatch(/data-testid="mirror-switch"[^>]*aria-checked="true"/);
    expect(on).toContain('Specchio');
    expect(on).toContain("Traccia metà capo: l&#x27;altra metà segue da sola.");
    c.dispatch({ type: 'edit', edit: { type: 'setSymmetry', on: false }, gesture: 1 });
    const off = html(c, MirrorSwitch);
    expect(off).toMatch(/aria-checked="false"/);
    expect(off).toContain('Spento: tracci le due metà separatamente.');
    c.dispatch({ type: 'setMode', mode: 'pieces' });
    expect(html(c, MirrorSwitch)).toBe('');
  });
  it('waits for the end of a gesture', () => {
    const c = lines();
    c.setInteraction({ gestureActive: true });
    expect(html(c, MirrorSwitch)).toMatch(/data-testid="mirror-switch"[^>]*disabled/);
  });
  it('a refusal says what to do', () => {
    const c = lines();
    c.dispatch({ type: 'edit', edit: { type: 'setSymmetry', on: false }, gesture: 1 });
    c.linesOnRight = true;
    const events: Event[] = [];
    c.onEvent((e) => events.push(e));
    c.dispatch({ type: 'edit', edit: { type: 'setSymmetry', on: true }, gesture: 2 });
    expect(c.getState()?.lines.symmetry).toBe(false);
    expect(events.at(-1)).toMatchObject({ type: 'commandRejected', reason: 'rightSide' });
    expect(strings.rejectReason.rightSide).toBe('Lo Specchio lavora su mezzo capo: togli prima le linee sul lato destro o a cavallo del centro.');
  });
});

describe('a piece on the fold on the table', () => {
  const c = mirrored();
  const out = html(c);
  it('draws its other half, lighter, and the fold with a word', () => {
    expect(out).toContain('data-testid="other-half-0"');
    expect(out).not.toContain('data-testid="other-half-1"'); // sewn at the back: no other half
    expect(out).toMatch(/class="pt-edge pt-fold"/);
    expect(out).toContain('data-testid="fold-label-0"');
    expect(out).toContain('>piega<');
  });
  it('has no band of margin on the fold, and has the entry in the legend', () => {
    expect(out).not.toMatch(/data-testid="margin-0-4294967293"/);
    expect(renderToStaticMarkup(createElement(LegendList))).toContain('</svg>Piega</li>');
  });
  it('puts the word beside the middle of the fold, on the side of the other half, and not when the fold is short on screen', () => {
    const s = c.getState()!.pattern;
    const paths = buildPiecePaths(s, c.getPatternGeometry());
    const front = paths.find((p) => p.id === 0)!;
    expect(front.unfoldedD.endsWith('Z')).toBe(true);
    const at = foldLabelOf(front, 1)!;
    const fold = front.edges[front.fold!]!;
    expect(Math.abs(at[0] - (front.atMm[0] + fold.mid[0]))).toBeCloseTo(11, 1);
    expect(foldLabelOf(front, 0.01)).toBeNull();
    expect(foldLabelOf(paths.find((p) => p.id === 1)!, 1)).toBeNull();
  });
  it('does not draw the other half on the sheets of a print', () => {
    const front = buildPiecePaths(c.getState()!.pattern, c.getPatternGeometry()).find((p) => p.id === 0)!;
    const draw = (showOther: boolean): string =>
      renderToStaticMarkup(createElement('svg', null, createElement(PatternPiece, { piece: front, color: '#fff', selected: false, selectedCurve: null, lit: undefined, showOther })));
    expect(draw(true)).toContain('other-half-0');
    expect(draw(false)).not.toContain('other-half-0');
  });
});

describe('how a piece is cut, with the mirror on', () => {
  it('says "Tagliare 1 sulla piega" for the fold, "Tagliare 2, uno in specchio" for a pair, nothing as a switch', () => {
    const c = mirrored();
    c.dispatch({ type: 'selectPiece', id: 0 });
    expect(html(c)).toContain('>Tagliare 1 sulla piega<');
    expect(html(c)).not.toContain('copies-switch');
    c.dispatch({ type: 'selectPiece', id: 1 });
    expect(html(c, PiecesBar)).toContain('>Tagliare 2, uno in specchio<');
  });
  it('is a switch again with the mirror off', () => {
    const c = mirrored();
    c.dispatch({ type: 'edit', edit: { type: 'setSymmetry', on: false }, gesture: 1 });
    c.dispatch({ type: 'selectPiece', id: 1 });
    expect(html(c, PiecesBar)).toContain('copies-switch');
    expect(html(c, PiecesBar)).not.toContain('cut-note');
  });
});

describe('the chips of the centre', () => {
  const select = (c: FakeClient, piece: number, curve: number): void => c.select({ type: 'edge', piece, curve });
  it('are three, with the one that is on lit and a line about it', () => {
    const c = mirrored();
    select(c, 0, CENTRE_FRONT);
    const out = html(c);
    expect(out).toMatch(/data-testid="centre-fold"[^>]*aria-pressed="true"/);
    expect(out).toMatch(/data-testid="centre-seam"[^>]*aria-pressed="false"/);
    expect(out).toMatch(/data-testid="centre-open"[^>]*aria-pressed="false"/);
    expect(out).toContain('Piega: si taglia sul tessuto piegato in doppio, senza cucitura');
    expect(out).toContain('>Piega · ');
    expect(out).not.toContain('margine 0 mm');
  });
  it('send setEdgeCentre with the centre of the edge, and say what the choice does', () => {
    const c = mirrored();
    select(c, 0, CENTRE_FRONT);
    expect(centreChoice(c.getState()!.pattern, c.getState()!.interaction.selection)).toEqual({ piece: 0, centre: CENTRE_FRONT, current: 'fold' });
    c.dispatch({ type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece: 0, curve: CENTRE_FRONT }, kind: 'seam' }, gesture: 1 });
    const out = html(c);
    expect(out).toMatch(/data-testid="centre-seam"[^>]*aria-pressed="true"/);
    expect(out).toContain('Cucitura: le due metà si cuciono al centro');
    expect(out).not.toContain('data-testid="other-half-0"');
    expect(edgeReadout(c.getState()!.pattern, [], c.getState()!.interaction.selection)).toMatch(/^Cucitura [A-Z] · /);
    c.dispatch({ type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece: 0, curve: CENTRE_FRONT }, kind: 'open' }, gesture: 2 });
    expect(html(c)).toContain('Aperto: resta aperto, per esempio per indossare il capo');
    expect(edgeReadout(c.getState()!.pattern, [], c.getState()!.interaction.selection)).toMatch(/^Centro aperto · /);
  });
  it('are not there for an edge that is not a centre', () => {
    const c = mirrored();
    select(c, 0, 2);
    expect(html(c)).not.toContain('centre-chips');
    expect(centreChoice(c.getState()!.pattern, c.getState()!.interaction.selection)).toBeNull();
    expect(centreChoice(null, null)).toBeNull();
  });
  it('wait for the end of a gesture', () => {
    const c = mirrored();
    select(c, 0, CENTRE_FRONT);
    c.setInteraction({ gestureActive: true });
    expect(html(c)).toMatch(/data-testid="centre-seam"[^>]*disabled/);
  });
});

describe('what stops the fold', () => {
  const twoFolds = { type: 'notOnFold', why: 'twoFolds' } as const;
  it('says what to do, for each cause', () => {
    expect(refusalSentence(twoFolds, false)).toBe(
      'tocca il centro davanti e il centro dietro: non può stare sulla piega da tutti e due i lati. Scegli Cucitura o Aperto per uno dei due.',
    );
    expect(refusalSentence({ type: 'notOnFold', why: 'bent' }, false)).toContain('Scegli Cucitura');
    expect(refusalSentence({ type: 'notOnFold', why: 'across' }, false)).toContain('sposta la linea');
  });
  it('is the status line of the table, with the name of the piece', () => {
    const c = mirrored();
    const pieces = c.getState()!.pattern.pieces.map((p) => (p.id === 2 ? { ...p, refused: twoFolds } : p));
    const s = statusLine(pieces, c.getState()!.pieces.pieces, null);
    expect(s?.tone).toBe('warn');
    expect(s?.text.startsWith('Cinturino: tocca il centro davanti e il centro dietro')).toBe(true);
  });
  it('stops the print with the name of the piece, for each cause', () => {
    const pieces = mirrored().getState()!.pieces.pieces;
    expect(printRefusal({ type: 'notOnFold', piece: 2, why: 'twoFolds' }, pieces)).toBe(
      'Cinturino tocca il centro davanti e il centro dietro: non può stare sulla piega da tutti e due i lati. Scegli Cucitura o Aperto per uno dei due, poi stampa.',
    );
    expect(printRefusal({ type: 'notOnFold', piece: 2, why: 'bent' }, pieces)).toMatch(/^Il centro di Cinturino non è dritto/);
    expect(printRefusal({ type: 'notOnFold', piece: 2, why: 'across' }, pieces)).toMatch(/^Cinturino passa oltre il centro/);
    expect(Object.keys(printStrings.foldRefusal)).toEqual(['twoFolds', 'bent', 'across']);
  });
  it('points at the centre back first, and the print selects that edge', () => {
    const c = mirrored();
    const band = c.getState()!.pattern.pieces.find((p) => p.id === 2);
    expect(foldEdgeToFix(band)).toEqual({ curve: CENTRE_FRONT });
    selectEdge(c, 2, CENTRE_FRONT);
    expect(c.getState()?.interaction.selection).toMatchObject({ type: 'edge', piece: 2, curve: CENTRE_FRONT });
    expect(foldEdgeToFix(undefined)).toBeNull();
  });
});
