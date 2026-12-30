import { expect, test } from '@playwright/test';
import { MAX_ACTIONS, MAX_PHRASES, MAX_SECONDS, SIZE, walkFirstGarment } from '../firstGarmentPath';

/** The path of `first-garment.spec.ts` with the interface in English: the same budgets, the same facts. */
test('first garment in English: from an empty memory to the PDF of the skirt', async ({ page }) => {
  test.setTimeout(120_000);
  const walk = await walkFirstGarment(page, undefined, SIZE, 'en');
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  expect(walk.actions).toBeLessThanOrEqual(MAX_ACTIONS);
  expect(walk.phrases).toBeLessThanOrEqual(MAX_PHRASES);
  expect(walk.seconds).toBeLessThan(MAX_SECONDS);
  expect(walk.errors).toEqual([]);
});
