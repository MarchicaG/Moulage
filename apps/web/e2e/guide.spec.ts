import { expect, test } from '@playwright/test';
import { boot, dispatch, frames } from './helpers';

/** The guide of the first garment (M5-T02), with the core for real; the full path with the pointer is T04. */

test('first start: three choices, the guide follows the facts and goes back with Annulla', async ({ page }) => {
  const errors = await boot(page);
  await expect(page.getByTestId('guide-pills')).toBeVisible();
  await expect(page.getByTestId('guide-pills').getByRole('button')).toHaveText(['Una gonna, ti guido', 'Parto da un esempio', 'Faccio da me']);
  await expect(page.getByTestId('guide-strip')).toHaveCount(0);

  await page.getByTestId('guide-start').click();
  await expect(page.getByTestId('guide-pills')).toHaveCount(0);
  await expect(page.getByTestId('guide-text')).toContainText('1 di 11');
  await expect(page.getByTestId('mode-lines')).toHaveAttribute('data-guide', 'true');

  await page.getByTestId('mode-lines').click();
  await expect(page.getByTestId('guide-text')).toHaveText('2 di 11 · Tocca la vita sul corpo e scegli Ricalca.');
  // The reference of the step is lit on the body: the command has gone to the core.
  await expect(page.getByTestId('guide-strip')).toHaveAttribute('data-highlight', 'waist');

  await dispatch(page, { type: 'traceReference', line: 'waist' });
  await expect(page.getByTestId('guide-text')).toHaveText('3 di 11 · Tocca la linea dei fianchi e scegli Ricalca.');
  await expect(page.getByTestId('guide-strip')).toHaveAttribute('data-highlight', 'hips');

  await page.getByTestId('undo').click();
  await expect(page.getByTestId('guide-text')).toContainText('2 di 11');
  await expect(page.getByTestId('guide-strip')).toHaveAttribute('data-highlight', 'waist');

  // Closed with a tap, back from Esempi -> Guidami, on the same step.
  await page.getByTestId('guide-close').click();
  await expect(page.getByTestId('guide-strip')).toHaveCount(0);
  await page.getByTestId('examples').click();
  await page.getByTestId('examples-guide').click();
  await expect(page.getByTestId('guide-text')).toContainText('2 di 11');
  await frames(page);
  expect(errors).toEqual([]);
});

test('a step done in another mode asks for the mode and does not change it', async ({ page }) => {
  await boot(page);
  await page.getByTestId('guide-start').click();
  await page.getByTestId('mode-lines').click();
  for (const line of ['waist', 'hips', 'sideL']) await dispatch(page, { type: 'traceReference', line });
  await expect(page.getByTestId('guide-text')).toHaveText('5 di 11 · Tocca Pezzi in alto.');
  await expect(page.getByTestId('mode-pieces')).toHaveAttribute('data-guide', 'true');
  await expect(page.getByTestId('mode-lines')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('guide-strip')).toHaveAttribute('data-highlight', '');
});

test('an example opened while the guide is open closes it and says so', async ({ page }) => {
  const errors = await boot(page);
  await page.getByTestId('guide-start').click();
  await expect(page.getByTestId('guide-text')).toContainText('1 di 11');
  await page.getByTestId('examples').click();
  await page.getByTestId('examples-corpetto').click();
  await expect(page.getByTestId('guide-strip')).toHaveCount(0);
  await expect(page.getByTestId('toasts')).toContainText('Hai aperto un altro capo');
  // Back with Guidami, on the step the new document tells.
  await page.getByTestId('examples').click();
  await page.getByTestId('examples-guide').click();
  await expect(page.getByTestId('guide-strip')).toBeVisible();
  expect(errors).toEqual([]);
});
