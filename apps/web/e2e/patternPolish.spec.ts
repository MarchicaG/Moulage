import { expect, test } from '@playwright/test';
import { boot, canvasBox, frames } from './helpers';

/** Polish of the Cartamodello view and of the empty start, on a 375 px phone. */

test.use({ viewport: { width: 375, height: 812 } });

test('the top bar is one row and its buttons are at least 44 px', async ({ page }) => {
  const errors = await boot(page);
  await page.getByTestId('mode-pattern').click();
  const bar = (await page.getByTestId('topbar').boundingBox())!;
  expect(bar.height).toBeLessThan(64);
  for (const id of ['mode-body', 'mode-lines', 'mode-pieces', 'mode-pattern', 'undo', 'redo', 'more']) {
    const b = (await page.getByTestId(id).boundingBox())!;
    expect(b.height, id).toBeGreaterThanOrEqual(44);
    expect(b.y + b.height, id).toBeLessThanOrEqual(bar.height + 0.5);
  }
  expect(errors).toEqual([]);
});

test('the bottom bar of the table is one row of at least 44 px buttons, with the status on two lines', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&esempio=corpetto');
  await page.getByTestId('mode-pattern').click();
  await expect(page.getByTestId('pattern-details-toggle')).toBeVisible({ timeout: 30_000 });
  await frames(page, 6);
  const bar = (await page.getByTestId('pattern-bar').boundingBox())!;
  expect(bar.height).toBeLessThanOrEqual(56);
  for (const id of ['pattern-details-toggle', 'pattern-fit', 'print-open']) {
    const b = (await page.getByTestId(id).boundingBox())!;
    expect(b.height, id).toBeGreaterThanOrEqual(44);
    expect(b.y, id).toBeGreaterThanOrEqual(bar.y - 0.5);
    expect(b.y + b.height, id).toBeLessThanOrEqual(bar.y + bar.height + 0.5);
  }
  // The sentence is clamped to two lines, not one, and the whole text stays in the page for a screen reader.
  const text = page.getByTestId('pattern-details-toggle').locator('.pt-bar-text');
  const lines = await text.evaluate((el) => Math.round(el.getBoundingClientRect().height / parseFloat(getComputedStyle(el).lineHeight)));
  expect(lines).toBeLessThanOrEqual(2);
  expect(errors).toEqual([]);
});

test('an empty document shows no dot and no sentence on the sizes', async ({ page }) => {
  const errors = await boot(page);
  await expect(page.getByTestId('sizes')).toBeVisible();
  await frames(page, 10);
  await expect(page.locator('.size-dot')).toHaveCount(0);
  await expect(page.getByTestId('sizes-summary')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('the examples of an empty document stay left of the mannequin, not over its feet', async ({ page }) => {
  const errors = await boot(page);
  const hint = (await page.getByTestId('start-hint').boundingBox())!;
  const canvas = await canvasBox(page);
  expect(hint.x).toBeGreaterThanOrEqual(0);
  expect(hint.x + hint.width).toBeLessThanOrEqual(canvas.x + canvas.width * 0.4);
  for (const b of await page.getByTestId('start-hint').getByRole('button').all()) {
    expect((await b.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  }
  expect(errors).toEqual([]);
});
