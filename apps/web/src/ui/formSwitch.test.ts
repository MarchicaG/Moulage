import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { FakeClient, sampleTable } from '../core/fakeClient';
import { CoreProvider } from '../core/react';
import type { PatternPieceView, PieceView } from '../generated';
import { FormSwitch, toggleForm } from './FormSwitch';
import { isWarning, statusLine } from './patternLogic';
import { PatternTable } from './PatternTable';
import { strings } from '../strings';

const issueText = strings.table.issue;

const html = (client: FakeClient, el: Parameters<typeof createElement>[0]) =>
  renderToStaticMarkup(createElement(CoreProvider, { client, children: createElement(el) }));

describe('Manichino switch', () => {
  it('is on by default, with its plain explanation', () => {
    const client = new FakeClient();
    const out = html(client, FormSwitch);
    expect(out).toContain('role="switch"');
    expect(out).toContain('aria-checked="true"');
    expect(out).toContain(strings.formHelp.on);
  });
  it('one tap sends setForm and closes the gesture, the state comes back from the core', () => {
    const client = new FakeClient();
    toggleForm(client);
    const [edit, end] = client.dispatched.slice(-2);
    expect(edit).toMatchObject({ type: 'edit', edit: { type: 'setForm', amount: 0 } });
    expect(end).toEqual({ type: 'endGesture', gesture: (edit as { gesture: number }).gesture });
    expect(client.getState()?.avatar.form).toBe(0);
    const out = html(client, FormSwitch);
    expect(out).toContain('aria-checked="false"');
    expect(out).toContain(strings.formHelp.off);
    toggleForm(client);
    expect(client.getState()?.avatar.form).toBe(1);
  });
  it('is disabled and sends nothing while a gesture is open', () => {
    const client = new FakeClient();
    client.setInteraction({ gestureActive: true });
    expect(html(client, FormSwitch)).toContain('disabled=""');
    const before = client.dispatched.length;
    toggleForm(client);
    expect(client.dispatched).toHaveLength(before);
    expect(client.getState()?.avatar.form).toBe(1);
  });
});

describe('tight and loose', () => {
  const sample = sampleTable();
  const names: PieceView[] = [
    { id: 0, name: 'Davanti', copies: 'one', cut: 'one', color: 0, status: { type: 'ok' }, areaMm2: 1 },
    { id: 1, name: 'Dietro', copies: 'one', cut: 'one', color: 0, status: { type: 'ok' }, areaMm2: 1 },
  ];
  const [front, back] = sample.pattern.pieces as [PatternPieceView, PatternPieceView];
  it('tight is a warning that says what to do, loose is a note that reassures', () => {
    expect(isWarning('tight')).toBe(true);
    expect(isWarning('loose')).toBe(false);
    expect(issueText.tight).toContain('pince');
    expect(issueText.loose).toContain('va bene');
    for (const k of ['flipped', 'overlap', 'edgeOff', 'failed'] as const) expect(issueText[k]).toMatch(/linea|pince/);
  });
  it('a tight piece gives a warning line, a loose one only an info line', () => {
    expect(statusLine([{ ...front, issue: 'tight' }], names, null)).toEqual({ text: `Davanti: ${issueText.tight}.`, tone: 'warn' });
    expect(statusLine([{ ...front, issue: 'loose' }], names, null)).toEqual({ text: `Davanti: ${issueText.loose}.`, tone: 'info' });
    // A warning elsewhere wins over a note.
    expect(statusLine([{ ...front, issue: 'loose' }, { ...back, issue: 'tight' }], names, null)?.tone).toBe('warn');
  });
  it('the selected piece shows both numbers', () => {
    const p = { ...front, issue: null, tightPct: 3.2, loosePct: 5.8 };
    expect(statusLine([p], names, { type: 'piece', id: 0 })?.text).toBe('Davanti: tira del 3%, abbonda del 6% rispetto al corpo');
    expect(statusLine([{ ...p, issue: 'tight' }], names, { type: 'piece', id: 0 })?.text).toContain('(tira del 3%, abbonda del 6%)');
  });
  it('snug is a note with its number; with loose over 10 the spare is added, the pull is not said twice', () => {
    expect(isWarning('snug')).toBe(false);
    const p = { ...front, issue: 'snug' as const, tightPct: 8.6, loosePct: 2 };
    expect(statusLine([p], names, null)).toEqual({ text: 'Davanti: Qui il tessuto tira un poco (9%): va bene per un capo aderente. Per più comodità aggiungi una pince o dell\'agio.', tone: 'info' });
    expect(statusLine([p], names, { type: 'piece', id: 0 })?.text).not.toContain('tira del');
    expect(statusLine([{ ...p, tightPct: 9, loosePct: 11 }], names, { type: 'piece', id: 0 })?.text).toMatch(/agio\. Altrove abbonda del 11%\.$/);
    expect(statusLine([p, { ...back, issue: 'tight' }], names, null)?.tone).toBe('warn');
  });
  it('the table marks a tight piece as an issue and a loose one as a note only', () => {
    const client = new FakeClient();
    client.showSampleTable();
    const pieces = sample.pattern.pieces.map((p) => ({ ...p, issue: p.id === 0 ? ('tight' as const) : ('loose' as const) }));
    client.setPattern({ ...sample.pattern, pieces }, sample.geometry);
    const out = html(client, PatternTable);
    expect(out).toMatch(/data-testid="table-piece-0"[^>]*data-issue="tight"/);
    expect(out).toMatch(/data-testid="table-piece-1"[^>]*data-note="loose"/);
    expect(out).not.toMatch(/data-testid="table-piece-1"[^>]*data-issue/);
    expect(out).toContain('data-testid="pattern-legend"');
  });
});
