import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { FakeClient } from '../core/fakeClient';
import type { ClosureView, EntryView, PatternPieceView, PatternView, PieceView, SewingStepView } from '../generated';
import { CENTRE_BACK, CENTRE_FRONT } from '../generated';
import { dragText } from '../input/tablePointer';
import { buttonsLine, entryLine } from '../ui/entryLogic';
import { facingState } from '../ui/facingLogic';
import { fileName, refusalText as fileRefusal } from '../ui/fileLogic';
import { stepLine } from '../ui/Guide';
import { SKIRT_RECIPE } from '../ui/guideRecipes';
import { hemText } from '../ui/linesLogic';
import { askedText, degText, edgeReadout, gatherText, letterOf, mmText, ratioText, spreadParts, statusLine } from '../ui/patternLogic';
import { coverText, refusalText, savedText, sheetsText, sizesRefusalText, warningLines } from '../ui/printLogic';
import { fabricLine, readyState, sewingList, sizesSummary } from '../ui/readyLogic';
import { catalog, setLanguage } from '.';
import { listOf } from './list';

beforeAll(() => setLanguage('en'));
afterAll(() => setLanguage('it'));

const names = [
  { id: 1, name: 'Front', status: { type: 'ok' } },
  { id: 2, name: '', status: { type: 'ok' } },
] as unknown as PieceView[];

describe('how a garment is put on, in English', () => {
  const entry = (over: Partial<EntryView>): { entry: EntryView; closures: [] } => ({
    entry: { verdict: 'yes', way: 'feet', side: null, at: 'waist', haveMm: 704, needMm: 962, shoulders: false, remedy: null, also: null, widen: [], widenZips: 0, ring: [], ...over } as EntryView,
    closures: [],
  });
  const zip = (mm: number, label: number) => ({ mm, label, parts: [{ curve: 7 }] }) as unknown as EntryView['remedy'];
  const line = (over: Partial<EntryView>) => entryLine(entry(over), letterOf);

  it('says the way in and what does not get through', () => {
    expect(line({})?.text).toBe('You step into it, feet first.');
    expect(line({ verdict: 'just', haveMm: 970 })?.text).toBe('You step into it, feet first. It goes on with little room to spare: the waist is 97 cm, for the 96 cm that go through it.');
    expect(line({ verdict: 'just', opened: true, haveMm: 930, needMm: 938 })?.text).toBe('You step into it, feet first. It is snug but it goes on, because the fabric gives: with the opening undone, the waist is 93 cm, for the 94 cm that go through it.');
    const no = line({ verdict: 'no', remedy: zip(190, 0) });
    expect(no?.text).toBe('It does not go past the hips: the waist is 70 cm, and 96 cm are needed.');
    expect(no?.first).toEqual({ head: 'You cannot get into it yet: it does not go past the hips', rest: 'The waist is 70 cm, and 96 cm are needed.' });
    expect(no?.action).toMatchObject({ text: 'Add the zip', title: '19 cm, seam A' });
  });

  it('says two zips, or what to widen', () => {
    const two = line({ verdict: 'no', remedy: zip(90, 0), also: zip(140, 2) });
    expect(two?.text).toMatch(/It needs two zips\.$/);
    expect(two?.action?.title).toBe('9 cm, seam A, and 14 cm, seam C');
    const widen = [{ at: 'waist', mm: 31 }, { at: 'hem', mm: 90 }] as EntryView['widen'];
    expect(line({ verdict: 'no', widen, widenZips: 1 })?.text).toMatch(/One zip is enough only if you widen the waist by 4 cm and the hem by 9 cm\.$/);
  });

  it('says what the buttons closed and what they leave', () => {
    expect(buttonsLine(undefined, { curve: CENTRE_FRONT, sewn: true, zip: 'left' })?.text).toBe(
      'The buttons are enough to put it on: the centre back is now sewn; the zip on the left, shut under the waistband, is gone and you sew the seam there. “Undo” puts everything back.',
    );
    expect(buttonsLine([{ curve: CENTRE_BACK, place: 'centreBack', kind: 'openNeeded' }], undefined)?.text).toBe(
      'The buttons are not enough to put it on, and the centre back stays open with no fastening: it needs a zip.',
    );
  });
});

describe('the order of sewing, in English', () => {
  const step = (kind: SewingStepView['kind'], label: number, count = 1, more: Partial<SewingStepView> = {}): SewingStepView => ({ kind, label, count, ...more });

  it('of a skirt with darts, a zip on the left and a waistband', () => {
    const closures = [{ curve: 3, place: 'left', labelCm: 22 }] as unknown as ClosureView[];
    const edges = [{ closure: 0, piece: 1, edge: 0, label: 4, openMm: [0, 220] }] as unknown as PatternView['closureEdges'];
    const steps = [step('dart', 0, 4), step('seam', 4, 2), step('zip', 0, 0, { closure: 0 }), step('band', 6), step('hem', 0, 0)];
    const said = sewingList(steps, closures, [], [], new Set(), edges);
    expect(said[0]).toBe('Sew darts A, B, C and D');
    expect(said[1]).toBe('Sew E to E and F to F; on E, on the left, leave the part for the zip open');
    expect(said[3]).toBe('Sew the waistband to the edge: G to G');
    expect(said[4]).toBe('Sew the hem');
  });

  it('of a dress open at the centre back, with a slit under it', () => {
    const opening = { back: true, whole: false, openMm: 233, totalMm: 548 };
    const slits = [{ curve: CENTRE_BACK, place: 'centreBack', labelCm: 20 }] as unknown as ClosureView[];
    const edges = [{ closure: 0, piece: 1, edge: 0, label: 1, openMm: [0, 200] }] as unknown as PatternView['slitEdges'];
    expect(sewingList([step('close', 1, 1, { opening })], [], slits, edges)).toEqual([
      'Join the two halves: sew B to B from the circle of the slit up to the circle, 23 cm from the top of this seam; above it the centre back stays open so that you can put the garment on: the zip goes there',
    ]);
    const two = sewingList([step('close', 8, 1, { opening: { ...opening, whole: true } }), step('close', 14, 1, { opening })]);
    expect(two).toEqual([
      'The centre back stays open from the finished top edge of the garment down to the circle (55 cm in all), so that you can put the garment on: the zip goes there. Do not sew I',
      'Join the two halves: sew O to O from the bottom up to the circle, 23 cm from the top of this seam, not from the top of the garment; above that, the seam is part of the opening already described',
    ]);
  });

  it('of the edges that are finished without a pattern piece', () => {
    const more = { neckline: false, top: true, armholes: 1 };
    expect(sewingList([step('openEdges', 0, 0, { place: 'centreFront' }), step('bias', 0, 0, { bias: more }), step('waistStrip', 0, 0)])).toEqual([
      'Turn in the two open edges of the centre front and sew them down, then sew on hooks and eyes to close them',
      'Finish the top edge and the armhole with the bias strips',
      'Sew on the strip of the waistband',
    ]);
  });

  it('of the two sides with the buttons that are sewn on as one', () => {
    expect(sewingList([step('overlap', 0, 0), step('overlap', 0, 0, { place: 'centreFront' })])).toEqual([
      'Lay the two sides with the buttons one over the other, centre on centre, the wearer’s right on top, and tack them together inside the seam allowance: the next seam takes them as one piece',
      'Lay the two sides with the buttons one over the other at the centre front, centre on centre, the wearer’s right on top, and tack them together inside the seam allowance: the waistband goes over the buttons and takes them as one piece',
    ]);
  });

  it('of a shirt dress with buttons: right and left are those of who wears it', () => {
    expect(sewingList([step('lap', 5), step('buttons', 0, 0)])).toEqual([
      'Sew the button facing to the front edge and turn it to the inside',
      'Make the buttonholes on the wearer’s right and sew the buttons on the wearer’s left',
    ]);
  });
});

describe('the print and the sizes, in English', () => {
  it('says why it stops and what to do', () => {
    expect(refusalText({ type: 'tooLarge', piece: 1 }, names)).toBe('Front does not fit on an A0 sheet: choose A4 to tape together.');
    expect(refusalText({ type: 'notOnFold', piece: 1, why: 'bent' }, names)).toMatch(/^The centre of Front is not straight .* Choose Seam for its centre, then print\.$/);
    expect(sizesRefusalText({ type: 'blocked', size: 50, why: { type: 'tooManyPages' } }, names)).toBe(
      'Size IT 50 cannot be printed: It would take too many sheets: choose A0 or make the garment smaller.',
    );
  });

  it('counts the sheets and the warnings', () => {
    expect(coverText({ pdf: { sheets: 6, instructions: 2 } }, 'a4')).toBe('With the instructions, 8 pages.');
    expect(coverText({ pdf: { sheets: 3, instructions: 2 } }, 'a0')).toBe(
      'The instructions are in the same PDF, on 2 A4 pages: print them at home. Take only the A0 sheets to the copy shop. 5 pages in all.',
    );
    expect(coverText({}, 'a4')).toBe('Plus instructions.');
    expect([1, 6].map((n) => sheetsText({ sheets: Array.from({ length: n }) as never }))).toEqual(['You need 1 sheet.', 'You need 6 sheets.']);
    const warnings = [{ type: 'seamOff', label: 2, diffMm: 3.2, pieces: [1, 2] }] as Parameters<typeof warningLines>[0];
    expect(warningLines(warnings, names)[0]?.text).toBe('Seam C does not match: its two edges differ by 3.2 mm. Move the line or add a dart.');
    expect(savedText(4, warnings, names).text).toBe(
      'PDF downloaded with 1 warning: the edges of seam C differ by 3.2 mm. Print at 100%, without fitting to the page, and measure the test square.',
    );
  });

  it('says the fabric, what is missing and the sizes that do not hold', () => {
    expect(fabricLine({ type: 'need', lengthMm: 1310, widthMm: 1400 } as Parameters<typeof fabricLine>[0], names)?.text).toBe('You need 1.4 m of fabric 140 cm wide, including an allowance for shrinkage.');
    expect(readyState(names, { printable: false, missing: { why: { type: 'blocked', why: { type: 'noPieces' } }, piece: null, curve: null } }).text).toBe('Not ready: there is no piece yet, make one in Pieces');
    const bad = [50, 52].map((size) => ({ size, state: 'warn', seamOff: true })) as unknown as NonNullable<Parameters<typeof sizesSummary>[0]>['checks'];
    expect(sizesSummary({ checks: bad })).toBe('At size IT 50 a seam does not match (and at IT 52).');
  });
});

describe('the table, in English', () => {
  it('writes the numbers with a point', () => {
    expect([mmText(3.24), mmText(3), ratioText(1.6), ratioText(2), ratioText(1.05), degText(22.5)]).toEqual(['3.2', '3', '1.6', '2.0', '1.05', '22.5']);
    expect(askedText({ type: 'ratio', ratio: 4.2 })).toBe('×4.2 · does not fit');
    expect(gatherText({ fromMm: 420, toMm: 280, ease: false })).toBe('gather from 420 to 280 mm');
    expect(gatherText({ fromMm: 281, toMm: 280, ease: true })).toBe('ease in from 281 to 280 mm');
    // The readout of an edge opened and gathered, as the end of a sleeve into its cuff: what it does, in centimetres.
    const hem = { kind: 'free', lenMm: 177, spread: 1.4, turnDeg: 13.6, gather: { fromMm: 177, toMm: 127, ease: false }, asked: null, wheelDeg: 0 } as Parameters<typeof spreadParts>[0][number];
    expect(spreadParts([hem], true).join(' · ')).toBe('opens by 5.1 cm (×1.4) · fans out by 13.6° · gathers from 17.7 to 12.7 cm');
    expect(hemText(500, null)?.short).toContain('50 cm');
  });

  it('names the edge selected, the hem dragged and what the core refuses', () => {
    const client = new FakeClient();
    client.showSampleTable();
    const pattern = client.getState()!.pattern;
    expect(edgeReadout(pattern, [], { type: 'edge', piece: 0, curve: 1 } as Parameters<typeof edgeReadout>[2])).toMatch(/^(Seams?|Hem|Free edge).* cm · allowance [\d.]+ cm/);
    const hem = pattern.pieces[0]!.edges.find((e) => e.hem)!;
    expect(dragText(pattern.pieces, { kind: 'hem', piece: 0, curve: hem.curve })).toMatch(/^hem \+\d+ mm$/);
    const piece = { id: 2, issue: null, refused: { type: 'spreadRefused', curve: 1, piece: 1, why: 'turn' }, tightPct: 0, loosePct: 0 } as unknown as PatternPieceView;
    expect(statusLine([piece], names, null)?.text).toContain(': this opening does not fit: it is too wide for the length of Front. Close the edge a little');
  });

  it('says the width of a facing with a point', () => {
    const facings = [{ curve: 1, widthMm: 45, problem: null, turned: false }];
    const state = facingState({ pieces: [], facings } as unknown as PatternView, { type: 'curve', id: 1 } as Parameters<typeof facingState>[1]);
    expect(state?.help).toContain('4.5');
  });
});

describe('the guide and the file, in English', () => {
  it('keeps every step within 90 characters with its counter', () => {
    SKIRT_RECIPE.forEach((step, index) => {
      const line = stepLine({ index, total: SKIRT_RECIPE.length, step, finished: false, needsMode: null });
      expect(line.length, line).toBeLessThanOrEqual(90);
    });
    expect(Object.keys(catalog.en.recipes.skirt)).toEqual(SKIRT_RECIPE.map((s) => s.text));
  });

  it('names a file and says why one does not open', () => {
    expect([fileName(null), fileName('Circle skirt')]).toEqual(['project.mou.json', 'circle-skirt.mou.json']);
    expect(fileRefusal({ type: 'notAProject' })).toBe('This file is not a Moulage project.');
  });
});

describe('the two languages', () => {
  it('say what to do next where there is nothing to put on, with the names of the modes', () => {
    for (const c of [catalog.it, catalog.en]) {
      for (const mode of [c.mode.lines, c.mode.pieces]) expect(c.worn.unavailable.noPieces).toContain(mode);
    }
  });

  it('refuse a flounce as a reason about the flounce, never as advice on the line selected', () => {
    // "This seam opens ...: choose another line" was read as what to do with the seam just made.
    for (const [c, name] of [[catalog.it, 'volant'], [catalog.en, 'flounce']] as const) {
      for (const text of Object.values(c.flounce.problem)) {
        expect(text.split(/[:.]/)[0], text).toContain(name);
        expect(text, text).not.toMatch(/scegli|choose/);
      }
    }
  });

  it('say how a dart is made wherever they ask for one before printing', () => {
    // There is no button for a dart: it is a line that ends inside the piece. Without the gesture the advice led nowhere.
    for (const [c, how] of [[catalog.it, /In Linee, traccia una pince d/], [catalog.en, /In Lines, draw a dart from/]] as const) {
      const said = [c.print.warning.tight('A', 18), c.print.refusal.flipped('A'), c.table.issue.tight, c.table.issue.flipped];
      for (const text of said) expect(text).toMatch(how);
    }
  });

  it('join a list each in its way', () => {
    expect([0, 1, 2, 3].map((n) => listOf(['A', 'B', 'C'].slice(0, n), 'and'))).toEqual(['', 'A', 'A and B', 'A, B and C']);
  });

  it('differ in every plain text of these areas, but for the words that are the same', () => {
    const leaves = (part: unknown, path: string): [string, string][] =>
      typeof part === 'string' ? [[path, part]] : typeof part === 'object' && part !== null ? Object.entries(part).flatMap(([k, v]) => leaves(v, `${path}.${k}`)) : [];
    const same: string[] = [];
    for (const area of ['file', 'print', 'entry', 'ready', 'recipes', 'table'] as const) {
      const it = new Map(leaves(catalog.it[area], area));
      for (const [path, text] of leaves(catalog.en[area], area)) if (it.get(path) === text) same.push(path);
    }
    expect(same).toEqual(['file.group', 'table.copiesMark']);
  });

  it('says the side of the wearer, never the "right side", which is a side of the fabric', () => {
    const { left, right } = catalog.en.zip.place;
    expect([left, right]).toEqual([' on the wearer’s left', ' on the wearer’s right']);
  });
});
