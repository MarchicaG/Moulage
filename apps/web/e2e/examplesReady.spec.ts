import { expect, test, type Page } from '@playwright/test';
import { EXAMPLES, type ExampleName } from '../src/core/examples';
import type { DrapeView, PatternView } from '../src/generated';
import { boot, dispatch, frames } from './helpers';

/**
 * Every garment of the menu Esempi opens ready to print, on a desktop and on a phone, and the four closed at the waist
 * have their zip and waistband, on the table and worn (M8-T19); the two with a flounce have it on both too, the buttoned ones their collar. With MOU_EXAMPLES_WORN=1 every one is worn, to look at.
 */

interface Hook {
  state(): { drape?: DrapeView; pattern?: PatternView };
}

const core = (page: Page) => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state());

/** The zip of the example, whole centimetres, and where it is. */
const CLOSED: Partial<Record<ExampleName, [number, string]>> = {
  pantaloni: [18, 'left'],
  'pantaloni-patta': [16, 'centreFront'],
  gonna: [25, 'centreBack'],
  'gonna-ruota': [20, 'centreBack'],
};

/** The flounce of the example: its line, its depth in mm, its rings and whether the other side has the same. */
const FLOUNCED: Partial<Record<ExampleName, [number, number, number, boolean]>> = {
  'gonna-volant': [1, 50, 3, false],
  'abito-volant': [14, 80, 2, true],
};

/** The buttoned examples have a shirt collar (M10), and the shirt its cuffs, 60 mm high. */
const COLLARED: Partial<Record<ExampleName, number[]>> = { camicia: [60], camicetta: [], 'abito-chemisier': [] };

async function open(page: Page, name: ExampleName, device: string): Promise<void> {
  const closed = CLOSED[name];
  const flounce = FLOUNCED[name];
  const worn = closed !== undefined || flounce !== undefined || COLLARED[name] !== undefined || process.env.MOU_EXAMPLES_WORN === '1';
  const errors = await boot(page, `e2e=1&ripresa=no&esempio=${name}&addosso=${worn ? 'si' : 'no'}`);
  if (worn) {
    await expect.poll(async () => (await core(page)).drape?.state.type ?? 'none', { timeout: 120_000 }).toBe('still');
    // The flounce is on the garment worn, not only in the pattern.
    expect((await core(page)).drape?.flounceLeftOut).toBeUndefined();
    for (const view of ['front', 'left', 'back']) {
      await dispatch(page, { type: 'cameraView', view });
      await page.waitForTimeout(800);
      await page.screenshot({ path: `test-results/example-${device}-${name}-${view}.png` });
    }
  }
  await page.getByTestId('mode-pattern').click();
  await expect(page.getByTestId('ready-line')).toHaveText(name === 'abito-monospalla' ? /^Non ci si entra ancora: non passa / : 'Pronto per la stampa', { timeout: 60_000 });
  await frames(page, 8);
  await page.screenshot({ path: `test-results/example-${device}-${name}-table.png` });
  const pattern = (await core(page)).pattern!;
  expect(pattern.pieces.map((p) => p.refused).filter((r) => r !== null)).toEqual([]);
  expect((pattern.closures ?? []).map((c) => [c.labelCm, c.place, c.problem, c.note])).toEqual(closed ? [[...closed, null, null]] : []);
  expect((pattern.bands ?? []).map((b) => [b.heightMm, b.problem])).toEqual(closed ? [[40, null]] : []);
  expect((pattern.flounces ?? []).map((r) => [r.curve, r.depthMm, r.rings, r.pair, r.problem])).toEqual(flounce ? [[...flounce, null]] : []);
  const cuffs = COLLARED[name];
  expect((pattern.collars ?? []).map((c) => c.problem)).toEqual(cuffs ? [null] : []);
  expect((pattern.cuffs ?? []).map((c) => [c.heightMm, c.problem])).toEqual((cuffs ?? []).map((mm) => [mm, null]));
  if (closed) {
    await expect(page.getByTestId('ready-entry-text')).toHaveText(/^Si infila dai piedi\./);
    await expect(page.getByTestId('ready-zip')).toHaveCount(0);
  }
  // The dress drawn from its sketch comes without a zip: the note and the button that puts it are what it is there for.
  if (name === 'abito-monospalla') {
    await page.getByTestId('ready-zip').click();
    await expect(page.getByTestId('ready-entry-text')).toHaveText(/^Si infila /);
    await expect(page.getByTestId('ready-line')).toHaveText('Pronto per la stampa');
    await page.screenshot({ path: `test-results/example-${device}-${name}-zip.png` });
  }
  expect(errors).toEqual([]);
}

for (const [device, use] of [
  ['desktop', { viewport: { width: 1440, height: 900 } }],
  ['phone', { viewport: { width: 390, height: 844 }, hasTouch: true }],
] as const) {
  test.describe(`on a ${device}`, () => {
    test.use(use);
    for (const name of EXAMPLES) {
      test(`${name} opens ready to print`, async ({ page }) => {
        test.setTimeout(180_000);
        await open(page, name, device);
      });
    }
  });
}
