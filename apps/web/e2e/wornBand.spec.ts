import { expect, test, type Page } from '@playwright/test';
import type { DrapeView, PatternView } from '../src/generated';
import { boot, dispatch, frames } from './helpers';

/** The waistband on the garment worn (M8-T17), in the browser: its shader runs, and its height is dragged on a garment that stays still. */

interface Hook {
  state(): { drape?: DrapeView; pattern?: PatternView };
}

const core = (page: Page) => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state());
const drape = async (page: Page) => (await core(page)).drape?.state.type ?? 'none';
const band = (page: Page, curve: number, mm: number | null, gesture: number | null = null) =>
  dispatch(page, { type: 'edit', edit: { type: 'setBand', curve, mm }, gesture });

test('the waistband is drawn, follows its height and goes', async ({ page }) => {
  test.setTimeout(180_000);
  const errors = await boot(page, 'e2e=1&ripresa=no&esempio=pantaloni&addosso=si');
  await expect.poll(() => drape(page), { timeout: 120_000 }).toBe('still');
  const waist = (await core(page)).pattern!.waist![0]!;
  await dispatch(page, { type: 'cameraView', view: 'front' });
  await page.waitForTimeout(800);
  const canvas = page.getByTestId('viewport-canvas');
  const shot = async (name: string) => {
    await frames(page, 6);
    return canvas.screenshot({ path: `test-results/worn-band-${name}.png` });
  };
  // The example comes with its band (M8-T19): first without.
  await band(page, waist, null);
  await expect.poll(() => drape(page)).toBe('still');
  const bare = await shot('0-none');
  await band(page, waist, 40);
  await expect.poll(() => drape(page)).toBe('still');
  const on = await shot('1-on');
  expect(on.equals(bare)).toBe(false);
  for (const mm of [50, 60, 70, 80]) {
    await band(page, waist, mm, 901);
    await frames(page, 1);
    expect(await drape(page)).toBe('still');
  }
  const high = await shot('2-high');
  expect(high.equals(on)).toBe(false);
  await dispatch(page, { type: 'endGesture', gesture: 901 });
  await frames(page, 4);
  expect(await drape(page)).toBe('still');
  await band(page, waist, null);
  await expect.poll(() => drape(page)).toBe('still');
  expect(errors).toEqual([]);
});
