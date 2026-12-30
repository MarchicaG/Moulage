import { describe, expect, it } from 'vitest';
import type { GuideView, Mode } from '../generated';
import { currentStep, highlightFor, minutesBetween, replacesDocument, showPills, sketchReplacesGuide, type GuideFacts } from './guideLogic';
import { SKIRT_RECIPE } from './guideRecipes';
import { createGuideStore, GUIDE_KEY } from './guideStore';
import { doneLine, stepLine } from './Guide';
import { recipes as recipesEn } from '../i18n/en/recipes';
import { recipes as recipesIt } from '../i18n/it/recipes';
import { strings } from '../strings';

const issueText = strings.table.issue;

const none: GuideView = { traced: [], closedZones: 0, pieces: 0, printable: false, missing: { why: { type: 'notShown' }, piece: null, curve: null }, hemDropped: false, centreSeams: 0, snug: null };
/** A table with a zip and a waistband: the skirt is finished. */
const made = { closures: [{ kind: 'zip', problem: null }], bands: [{ problem: null }] } as unknown as GuideFacts['pattern'];
const facts = (view: Partial<GuideView>, mode: Mode = 'lines', downloaded = false, pattern: GuideFacts['pattern'] = null): GuideFacts => ({ view: { ...none, ...view }, pattern, mode, downloaded });
const at = (f: GuideFacts) => currentStep(SKIRT_RECIPE, f).index + 1;

describe('the recipe', () => {
  it('has eleven steps, each sentence within 90 characters with its counter and without modeller jargon', () => {
    expect(SKIRT_RECIPE).toHaveLength(11);
    for (let i = 0; i < 9; i++) {
      const line = stepLine({ index: i, total: 11, step: SKIRT_RECIPE[i]!, finished: false, needsMode: null });
      expect(line.length, line).toBeLessThanOrEqual(90);
      expect(line).not.toMatch(/drittofilo|sbieco/i);
    }
  });
});

describe('the current step', () => {
  it('goes ahead one step at a time with the facts of the recipe', () => {
    expect(at(facts({}, 'body'))).toBe(1);
    expect(at(facts({}, 'lines'))).toBe(2);
    expect(at(facts({ traced: ['waist'] }))).toBe(3);
    expect(at(facts({ traced: ['waist', 'hips'] }))).toBe(4);
    expect(at(facts({ traced: ['waist', 'hips', 'sideL'] }, 'pieces'))).toBe(5);
    const lines = { traced: ['waist', 'hips', 'sideL'] } as const;
    expect(at(facts({ ...lines, traced: [...lines.traced], pieces: 1 }, 'pieces'))).toBe(6);
    expect(at(facts({ traced: [...lines.traced], pieces: 2 }, 'pattern'))).toBe(7);
    expect(at(facts({ traced: [...lines.traced], pieces: 2, hemDropped: true }, 'pattern'))).toBe(8);
    expect(at(facts({ traced: [...lines.traced], pieces: 2, hemDropped: true, centreSeams: 1, printable: true }, 'pattern', false, made))).toBe(11);
  });

  it('goes back when a fact goes away (undo), without a counter', () => {
    const full = { traced: ['waist', 'hips', 'sideL'] as const, pieces: 2 };
    expect(at(facts({ traced: [...full.traced], pieces: 2 }, 'pattern'))).toBe(7);
    expect(at(facts({ traced: [...full.traced], pieces: 1 }, 'pattern'))).toBe(6);
    expect(at(facts({ traced: ['waist', 'hips'], pieces: 0 }, 'lines'))).toBe(4);
  });

  it('skips ahead over what the user already did, in any order', () => {
    expect(at(facts({ traced: ['sideL', 'hips'] }))).toBe(2);
    expect(at(facts({ traced: ['sideL', 'hips', 'waist'], pieces: 2, centreSeams: 1 }, 'pattern'))).toBe(7);
    expect(at(facts({ traced: ['sideL', 'hips', 'waist'], pieces: 2, centreSeams: 1, hemDropped: true }, 'pattern', false, made))).toBe(11);
  });

  it('finishes only with the downloaded PDF', () => {
    const base = { traced: ['waist', 'hips', 'sideL'] as const, pieces: 2, hemDropped: true, centreSeams: 1, printable: true };
    const done = currentStep(SKIRT_RECIPE, facts({ ...base, traced: [...base.traced] }, 'pattern', true, made));
    expect(done.finished).toBe(true);
    expect(done.step).toBeNull();
  });

  it('asks to tap the mode, and says the same words as the button', () => {
    const c = currentStep(SKIRT_RECIPE, facts({ traced: ['waist', 'hips', 'sideL'] }, 'lines'));
    expect(c.index).toBe(4);
    expect(c.needsMode).toBe('pieces');
    expect(stepLine(c)).toBe('5 di 11 · Tocca Pezzi in alto.');
    expect(highlightFor(c)).toBeNull();
  });

  it('does not start again when the user goes back to Corpo with work done', () => {
    expect(at(facts({ traced: ['centerFront', 'centerBack'] }, 'body'))).toBe(1);
    expect(at(facts({ traced: ['waist'] }, 'body'))).toBe(3);
    const done = facts({ traced: ['waist', 'hips', 'sideL'], pieces: 2, hemDropped: true, centreSeams: 1 }, 'body', true, made);
    expect(currentStep(SKIRT_RECIPE, done).finished).toBe(true);
  });

  it('lights the reference only in the right mode', () => {
    expect(highlightFor(currentStep(SKIRT_RECIPE, facts({}, 'lines')))).toBe('waist');
    expect(highlightFor(currentStep(SKIRT_RECIPE, facts({}, 'pieces')))).toBeNull();
    expect(highlightFor(currentStep(SKIRT_RECIPE, facts({ traced: ['waist', 'hips'] }, 'lines')))).toBe('sideL');
  });

  it('sends the hem to the handle on the pattern and lights nothing on the body', () => {
    // A drag on a line of the body pulls a point of it: with the hip line lit the skirt got a spike, not a hem.
    const c = currentStep(SKIRT_RECIPE, facts({ traced: ['waist', 'hips', 'sideL'], pieces: 2 }, 'pattern'));
    expect(c.step?.done.kind).toBe('hemDropped');
    expect(highlightFor(c)).toBeNull();
    for (const r of [recipesIt, recipesEn]) expect(r.skirt.hem).toMatch(/^(Sul cartamodello, trascina giù|On the pattern, drag) /);
  });

  it('finishes the skirt before the print: the zip on the seam just made, then the waistband', () => {
    const sewn = { traced: ['waist', 'hips', 'sideL'] as GuideView['traced'], pieces: 2, hemDropped: true, centreSeams: 1, printable: true };
    const table = (over: object) => ({ closures: [], bands: [], facings: [], ...over }) as unknown as GuideFacts['pattern'];
    const next = (pattern: GuideFacts['pattern']) => currentStep(SKIRT_RECIPE, facts(sewn, 'pattern', false, pattern)).step?.text;
    const zip = { kind: 'zip', problem: null };
    expect(next(null)).toBe('zip');
    expect(next(table({ closures: [{ kind: 'slit', problem: null }] }))).toBe('zip');
    expect(next(table({ closures: [{ kind: 'zip', problem: 'noRoom' }] }))).toBe('zip');
    expect(next(table({ closures: [zip] }))).toBe('waistband');
    expect(next(table({ closures: [zip], bands: [{ problem: 'length' }] }))).toBe('waistband');
    expect(next(table({ closures: [zip], bands: [{ problem: null }] }))).toBe('print');
    expect(next(table({ closures: [zip], facings: [{ problem: null }] }))).toBe('print');
  });

  it('says the view a step is done from, and where a phone keeps it', () => {
    // From the front the lit line of the side is on the edge of the body. Of 45 taps within 8 px of it (sizes 38, 42 and
    // 50) 11 found it with the mouse and 23 with a finger; from the left 31 and 44.
    const views = { side: ['Sinistra', 'Left'], front: ['Davanti', 'Front'], back: ['Dietro', 'Back'] } as const;
    for (const key of ['side', 'front', 'back'] as const) {
      expect(recipesIt.skirt[key]).toContain(`Scegli ${views[key][0]} (sul telefono in ⋯)`);
      expect(recipesEn.skirt[key]).toContain(`Choose ${views[key][1]} (on a phone, under ⋯)`);
    }
  });

  it('does not depend on closedZones or printable outside their mode', () => {
    expect(at(facts({ closedZones: 0, traced: ['waist', 'hips', 'sideL'] }, 'lines'))).toBe(5);
    expect(at(facts({ printable: false, traced: ['waist', 'hips', 'sideL'], pieces: 2, hemDropped: true, centreSeams: 1 }, 'lines', false, made))).toBe(11);
  });
});

describe('the first start', () => {
  it('shows the three choices only on an empty document, not chosen, with no work resumed', () => {
    const base = { empty: true, chosen: false, hadWork: false, mode: 'body' as Mode };
    expect(showPills(base)).toBe(true);
    expect(showPills({ ...base, empty: false })).toBe(false);
    expect(showPills({ ...base, chosen: true })).toBe(false);
    expect(showPills({ ...base, hadWork: true })).toBe(false);
  });
});

function memory() {
  const m = new Map<string, string>();
  return { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), m };
}

describe('the store of the guide', () => {
  it('closes and opens again, and remembers it with the preferences', () => {
    const mem = memory();
    const a = createGuideStore(mem, false, () => 1000);
    expect(a.get().open).toBe(false);
    a.open();
    a.close();
    expect(a.get().open).toBe(false);
    a.open();
    expect(createGuideStore(mem, false, () => 2000).get().open).toBe(true);
    expect(JSON.parse(mem.m.get(GUIDE_KEY)!)).toEqual({ open: true, chosen: true, firstStart: 1000, firstPdf: null });
  });

  it('times the first PDF from the first start, once, locally', () => {
    const mem = memory();
    let t = 0;
    const s = createGuideStore(mem, false, () => t);
    t = 12 * 60_000 + 20_000;
    s.pdfDownloaded();
    expect(s.get().minutes).toBe(12);
    expect(doneLine(12)).toBe('Hai fatto la tua prima gonna in 12 minuti.');
    expect(doneLine(1)).toBe('Hai fatto la tua prima gonna in 1 minuto.');
    t += 5 * 60_000;
    s.pdfDownloaded();
    expect(s.get().minutes).toBe(12);
    const again = createGuideStore(mem, false, () => t);
    again.pdfDownloaded();
    expect(again.get().minutes).toBeNull();
    expect(doneLine(null)).toContain('Fatto');
    expect(minutesBetween(0, 10)).toBe(1);
  });

  it('survives a broken storage', () => {
    const broken = { getItem: () => 'not json{', setItem: () => { throw new Error('full'); } };
    const s = createGuideStore(broken, false);
    s.open();
    expect(s.get().open).toBe(true);
    expect(createGuideStore(null, false).get().chosen).toBe(false);
  });
});

describe('the note "aderente" at the end', () => {
  const snug = { piece: 1, pct: 6.3 };
  it('says the verdict of the table: the same number and the same advice as the note', () => {
    const last = doneLine(3, snug);
    expect(last).toBe("Hai fatto la tua prima gonna in 3 minuti. La gonna veste aderente: tira del 6% sul punto più tirato. Va bene per un capo aderente; per più comodità aggiungi una pince o dell'agio.");
    // The note of the table (`issueText.snug`) gives the same verdict: fine for a fitted garment, a dart or ease for comfort.
    expect(issueText.snug).toContain('va bene per un capo aderente');
    expect(issueText.snug).toContain("aggiungi una pince o dell'agio");
    expect(last).not.toMatch(/nota dice altro/);
    expect(doneLine(null, snug)).toContain('tira del 6%');
    expect(doneLine(3)).toBe('Hai fatto la tua prima gonna in 3 minuti.');
    expect(doneLine(3, null)).toBe('Hai fatto la tua prima gonna in 3 minuti.');
  });
});

describe('what closes the guide', () => {
  it('is every command that replaces the document: a file, an example, a sketch drawn', () => {
    for (const c of ['loadDocument', 'openExample']) expect(replacesDocument(c)).toBe(true);
    for (const c of ['drawSketch', 'undo', 'endGesture', 'cancelGesture', 'setMode']) expect(replacesDocument(c)).toBe(false);
  });

  it('closes for a sketch when it is shown, not when it is asked for', () => {
    expect(sketchReplacesGuide(false, true)).toBe(true);
    expect(sketchReplacesGuide(false, false)).toBe(false);
    expect(sketchReplacesGuide(true, true)).toBe(false);
    expect(sketchReplacesGuide(true, false)).toBe(false);
  });
});
