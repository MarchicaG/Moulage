import { expect, test } from '@playwright/test';
import { boot, frames, unfold } from '../helpers';

/** What a walk by hand found (31 December): each is looked at on the screen, as the one who sews sees it. */

test('on a short phone the three ways to start are all in sight', async ({ page }) => {
  // 390 × 664: a phone with the bars of its browser.
  await page.setViewportSize({ width: 390, height: 664 });
  const errors = await boot(page, 'e2e=1&ripresa=no');
  const body = (await page.getByTestId('viewport-canvas').boundingBox())!;
  for (const id of ['guide-start', 'guide-examples', 'guide-alone']) {
    await expect(page.getByTestId(id)).toBeInViewport({ ratio: 1 });
    const box = (await page.getByTestId(id).boundingBox())!;
    // Inside the card, which is over the body and does not scroll: nothing of it is cut.
    expect(box.y + box.height, id).toBeLessThanOrEqual(body.y + body.height);
  }
  const card = page.getByTestId('guide-pills').locator('xpath=..');
  expect(await card.evaluate((el) => el.scrollHeight - el.clientHeight)).toBeLessThanOrEqual(0);
  expect(errors).toEqual([]);
});

test('the slider of an elastic stays beside its switch', async ({ page }) => {
  test.setTimeout(60_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const errors = await boot(page, 'e2e=1&ripresa=no&example=gonna');
  await page.getByTestId('mode-pattern').click();
  // The waist of the front: its border with the waistband.
  const waist = page.locator('[data-testid^="table-extra-waistband-"]').first();
  await expect(waist).toBeVisible({ timeout: 30_000 });
  await waist.click();
  await page.getByTestId('edge-more').click();
  await page.getByTestId('elastic-switch').click();
  await expect(page.getByTestId('elastic-slider')).toBeVisible();
  await frames(page, 4);
  const chip = (await page.getByTestId('elastic-switch').boundingBox())!;
  const slider = (await page.getByTestId('elastic-slider').boundingBox())!;
  expect(Math.abs(slider.y + slider.height / 2 - (chip.y + chip.height / 2)), 'on one row').toBeLessThan(chip.height / 2);
  expect(slider.x - (chip.x + chip.width), 'right after it').toBeLessThan(16);
  expect(slider.x).toBeGreaterThanOrEqual(chip.x + chip.width);
  expect(errors).toEqual([]);
});

test('on a phone the sentence of a slider is right over it', async ({ page }) => {
  test.setTimeout(60_000);
  await page.setViewportSize({ width: 390, height: 844 });
  const errors = await boot(page, 'e2e=1&ripresa=no&example=gonna');
  await page.getByTestId('mode-pattern').click();
  const waist = page.locator('[data-testid^="table-extra-waistband-"]').first();
  await expect(waist).toBeVisible({ timeout: 30_000 });
  await waist.click();
  await expect(page.getByTestId('band-slider')).toBeVisible();
  await frames(page, 4);
  const help = (await page.getByTestId('band-help').boundingBox())!;
  const slider = (await page.getByTestId('band-slider').boundingBox())!;
  expect(help.y + help.height, 'over it').toBeLessThanOrEqual(slider.y);
  expect(slider.y - (help.y + help.height), 'and near').toBeLessThan(40);
  await expect(page.getByTestId('band-help')).toBeInViewport({ ratio: 1 });
  expect(errors).toEqual([]);
});

test('the undo of a finish of the neckline is named after the finish chosen', async ({ page }) => {
  test.setTimeout(60_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  const errors = await boot(page, 'e2e=1&ripresa=no&example=camicia');
  await page.getByTestId('mode-pattern').click();
  const collar = page.locator('[data-testid^="table-extra-collar-"]').first();
  await expect(collar).toBeVisible({ timeout: 30_000 });
  await collar.click();
  await unfold(page, 'finish-facing');
  await page.getByTestId('finish-facing').click();
  await expect(page.getByTestId('finish-facing')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('undo')).toHaveAttribute('title', 'Undo: Facing');
  await expect(collar).toHaveCount(0);
  await page.getByTestId('finish-collar').click();
  await expect(page.getByTestId('finish-collar')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('undo')).toHaveAttribute('title', 'Undo: Collar');
  await expect(page.locator('[data-testid^="table-extra-facing-"]')).toHaveCount(0);
  await expect(page.getByTestId('collar-help')).toContainText('Bias or facing: takes the collar off the pattern.');
  await page.getByTestId('finish-bias').click();
  await expect(page.getByTestId('finish-bias')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('undo')).toHaveAttribute('title', 'Undo: Bias');
  await expect(page.locator('[data-testid^="table-extra-collar-"]')).toHaveCount(0);
  expect(errors).toEqual([]);
});

