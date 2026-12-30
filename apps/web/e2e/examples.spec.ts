import { expect, test, type Page } from '@playwright/test';
import type { PatternView, PiecesView, UiUpdate } from '../src/generated';
import { boot, dispatch, frames } from './helpers';

/**
 * The reference garments opened with `?esempio=` (M2, "capi d'esempio"), with the core for real. Since M3-T20 the
 * examples are the garments traced for the mirror (`tests/golden/gonna-piega`, `corpetto-piega`): nine and four
 * lines, the centres given by the Specchio, the front on the fold.
 */

interface Hook {
  state(): Pick<UiUpdate, 'lines' | 'pieces' | 'pattern' | 'avatar' | 'history' | 'interaction'>;
}

const snapshot = (page: Page) =>
  page.evaluate(() => {
    const s = (window as unknown as { __mouE2E: Hook }).__mouE2E.state();
    return {
      curves: s.lines?.curves.length ?? 0,
      mirror: s.lines?.symmetry ?? null,
      pieces: (s.pieces as PiecesView | undefined)?.pieces ?? [],
      pattern: (s.pattern as PatternView | undefined) ?? null,
      size: s.avatar?.size ?? null,
      undo: s.history?.undoLabel ?? null,
    };
  });

/**
 * Per seam between pieces, by its letter, the two sides as sewn (`sewnMm`): an opened side (the crown of the puffed
 * sleeve, gathered into the armhole) is its printed length over its ratio, a side not opened its printed length.
 */
function seams(pattern: PatternView): Map<number, [number, number]> {
  const out = new Map<number, [number, number]>();
  for (const seam of pattern.seams) if (seam.kind === 'join') out.set(seam.label, seam.sewnMm);
  return out;
}

/** Every piece `ok`, on the table with a contour and no longer `stale`. */
async function settledTable(page: Page, count: number): Promise<PatternView> {
  await expect
    .poll(
      async () => {
        const s = await snapshot(page);
        const ok = s.pieces.length === count && s.pieces.every((p) => p.status.type === 'ok');
        const flat = s.pattern !== null && s.pattern.pieces.length === count && s.pattern.pieces.every((p) => !p.stale && p.outline.count >= 3);
        return ok && flat;
      },
      { timeout: 30_000 },
    )
    .toBe(true);
  return (await snapshot(page)).pattern!;
}

function expectSeamsEqual(pattern: PatternView, what: string): Map<number, [number, number]> {
  const pairs = seams(pattern);
  expect(pairs.size, `${what}: seams`).toBeGreaterThan(0);
  for (const [label, [a, b]] of pairs) {
    expect(a, `${what}: seam ${label} measured`).toBeGreaterThan(0);
    expect(Math.abs(a - b), `${what}: seam ${label}: ${a} vs ${b}`).toBeLessThan(0.1);
  }
  return pairs;
}

for (const [name, curves, count] of [
  ['corpetto', 9, 2],
  ['gonna', 4, 2],
  // The bodice with a sleeve (M3-T35): the sleeve as traced, and puffed (crown ×1.4 into the armhole, hem gathered).
  ['corpetto-manica', 11, 3],
  ['manica-sbuffo', 11, 3],
  // The sleeve down to the wrist, in two pieces, and the trousers (M7).
  ['manica-lunga', 12, 4],
  ['pantaloni', 6, 2],
  ['pantaloni-patta', 6, 2],
  ['tuta', 14, 4],
  ['abito-lungo', 14, 6],
  // The dress (M3-T41): the bodice and the skirt at half a circle on one waist.
  ['abito', 11, 4],
  // The guided skirt and the dress with a flounce (M8): the lines and the pieces are those without it.
  ['gonna-volant', 3, 2],
  ['abito-volant', 11, 4],
] as const) {
  test(`?esempio=${name} opens the garment, lays it on the table and follows a size`, async ({ page }) => {
    const errors = await boot(page, `e2e=1&esempio=${name}`);
    await expect.poll(async () => (await snapshot(page)).curves, { timeout: 10_000 }).toBe(curves);
    const opened = await snapshot(page);
    // An example goes on the body as it is: here that of a new document.
    expect(opened.size, 'the body of a new document').toBe(42);
    expect(opened.undo).toEqual({ type: 'loadDocument' });
    expect(opened.mirror, 'the Specchio is on: the example is traced for it').toBe(true);
    await expect.poll(async () => (await snapshot(page)).pieces.map((p) => p.status.type), { timeout: 20_000 })
      .toEqual(Array.from({ length: count }, () => 'ok'));
    // Nothing to start from any more: the hint with the examples is gone.
    await expect(page.getByTestId('examples-hint')).toHaveCount(0);

    await page.getByTestId('mode-pattern').click();
    const table = await settledTable(page, count);
    for (const p of table.pieces) {
      const piece = page.getByTestId(`table-piece-${p.id}`);
      await expect(piece).toBeVisible();
      await expect(piece).toHaveAttribute('data-stale', 'false');
      expect(await piece.locator('.pt-fill').getAttribute('d')).toMatch(/^M.+Z?$/);
    }
    if (name === 'manica-sbuffo') {
      // The crown printed ×1.4 its armhole, and the seam still matched: it is gathered in.
      const ratios = table.pieces.flatMap((p) => p.edges.map((e) => Math.round(e.spread * 10) / 10));
      expect(ratios).toContain(1.4);
      expect(ratios).toContain(1.6);
    }
    const at42 = expectSeamsEqual(table, `${name} 42`);
    console.log(`${name} 42 seams (letter: [side 0, side 1] as sewn) mm:`, JSON.stringify([...at42]));

    // A size: the pieces follow and come back exact.
    await dispatch(page, { type: 'applySize', size: 38, gesture: 900_001 });
    await expect.poll(async () => (await snapshot(page)).size).toBe(38);
    await frames(page);
    const at38 = expectSeamsEqual(await settledTable(page, count), `${name} 38`);
    console.log(`${name} 38 seams mm:`, JSON.stringify([...at38]));
    expect(errors).toEqual([]);
  });
}

test('the examples open from the start hint and from the top bar, and an undo brings the work back', async ({ page }) => {
  const errors = await boot(page);
  // The very first start offers three choices; the second one shows the examples.
  await expect(page.getByTestId('guide-pills')).toBeVisible();
  await page.getByTestId('guide-examples').click();
  await expect(page.getByTestId('guide-pills')).toHaveCount(0);
  await expect(page.getByTestId('examples-hint')).toBeVisible();
  await page.getByTestId('example-gonna').click();
  await expect.poll(async () => (await snapshot(page)).curves, { timeout: 10_000 }).toBe(4);
  await expect(page.getByTestId('examples-hint')).toHaveCount(0);

  // Over a document that has lines: one undo step, said by a notice; no dialog.
  await page.getByTestId('examples').click();
  await expect(page.getByTestId('examples-list')).toBeVisible();
  await page.getByTestId('examples-corpetto').click();
  await expect(page.getByTestId('examples-list')).toHaveCount(0);
  await expect.poll(async () => (await snapshot(page)).curves, { timeout: 10_000 }).toBe(9);
  // The example of before was not saved: the notice says so and its button undoes the replacement.
  await expect(page.getByTestId('toast')).toContainText('non era salvato');
  await page.getByTestId('toast-action').click();
  await expect.poll(async () => (await snapshot(page)).curves).toBe(4);
  await page.getByTestId('redo').click();
  await expect.poll(async () => (await snapshot(page)).curves).toBe(9);
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await snapshot(page)).curves).toBe(4);
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await snapshot(page)).curves).toBe(0);
  await expect(page.getByTestId('examples-hint')).toBeVisible();
  expect(errors).toEqual([]);
});

test('an example opened after setting a size keeps that size: the garment comes on the body as it is', async ({ page }) => {
  const errors = await boot(page);
  await dispatch(page, { type: 'applySize', size: 38, gesture: 900_002 });
  await expect.poll(async () => (await snapshot(page)).size).toBe(38);
  await page.getByTestId('guide-examples').click();
  await page.getByTestId('example-corpetto').click();
  await expect.poll(async () => (await snapshot(page)).curves, { timeout: 10_000 }).toBe(9);
  const opened = await snapshot(page);
  expect(opened.size, 'still 38').toBe(38);
  expect(opened.undo).toEqual({ type: 'loadDocument' });
  await expect.poll(async () => (await snapshot(page)).pieces.map((p) => p.status.type), { timeout: 20_000 }).toEqual(['ok', 'ok']);
  // Undo takes the example away and leaves the body at 38.
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await snapshot(page)).curves).toBe(0);
  expect((await snapshot(page)).size).toBe(38);
  expect(errors).toEqual([]);
});

test('an example brings the Specchio as it is traced: opened with the Specchio off it turns it on, and one undo gives it back off', async ({ page }) => {
  const errors = await boot(page);
  await dispatch(page, { type: 'edit', edit: { type: 'setSymmetry', on: false }, gesture: null });
  await expect.poll(async () => (await snapshot(page)).mirror).toBe(false);
  await page.getByTestId('guide-examples').click();
  await page.getByTestId('example-corpetto').click();
  await expect.poll(async () => (await snapshot(page)).curves, { timeout: 10_000 }).toBe(9);
  expect((await snapshot(page)).mirror, 'on, with the example').toBe(true);
  // The pieces are on the fold and nothing is refused: the table is the garment, not an error.
  await expect.poll(async () => (await snapshot(page)).pieces.map((p) => p.status.type), { timeout: 20_000 }).toEqual(['ok', 'ok']);
  await page.getByTestId('mode-pattern').click();
  const table = await settledTable(page, 2);
  expect(table.pieces.map((p) => p.refused)).toEqual([null, null]);
  expect(table.pieces.map((p) => p.unfolded.count > 0)).toEqual([true, false]);
  // One undo: the lines and the Specchio of before, together.
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await snapshot(page)).curves).toBe(0);
  expect((await snapshot(page)).mirror).toBe(false);
  expect(errors).toEqual([]);
});

test('the one-shoulder dress opens from its sketch: pieces appear, one undo removes it', async ({ page }) => {
  const errors = await boot(page);
  await page.getByTestId('guide-examples').click();
  await page.getByTestId('example-abito-monospalla').click();
  await expect.poll(async () => (await snapshot(page)).pieces.length, { timeout: 30_000 }).toBeGreaterThan(0);
  await expect.poll(async () => (await snapshot(page)).undo, { timeout: 30_000 }).toEqual({ type: 'drawGarment' });
  await expect.poll(async () => (await snapshot(page)).pieces.every((p) => p.status.type === 'ok'), { timeout: 30_000 }).toBe(true);
  // Kept: one undo takes the whole garment away.
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await snapshot(page)).curves).toBe(0);
  expect((await snapshot(page)).pieces).toHaveLength(0);
  expect(errors).toEqual([]);
});

for (const [name, viewport] of [['desktop', { width: 1440, height: 900 }], ['phone', { width: 390, height: 844 }]] as const) {
  test(`in Linee on an empty document the sentence is whole and every example can be reached: ${name}`, async ({ page }) => {
    await page.setViewportSize(viewport);
    const errors = await boot(page);
    await page.getByTestId('guide-examples').click();
    await page.getByTestId('mode-lines').click();
    // Only Linee says how to draw. On a phone the box goes from over the body to the tray with it: before that it is the old one.
    await expect(page.getByTestId('hint')).toBeVisible();
    for (const id of ['start-hint', 'hint']) {
      await expect(page.getByTestId(id)).toBeVisible();
      const b = (await page.getByTestId(id).boundingBox())!;
      expect(b.x, id).toBeGreaterThanOrEqual(0);
      expect(b.x + b.width, id).toBeLessThanOrEqual(viewport.width);
    }
    const buttons = page.getByTestId('start-hint').getByRole('button');
    for (const button of [buttons.first(), buttons.last()]) {
      await button.scrollIntoViewIfNeeded();
      await expect(button).toBeInViewport({ ratio: 0.95 });
    }
    expect(errors).toEqual([]);
  });
}
