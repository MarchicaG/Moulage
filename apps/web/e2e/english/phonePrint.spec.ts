import { expect, test } from '@playwright/test';
import { boot, frames } from '../helpers';

/** The print sheet in English on a phone upright leaves the table as much room as the Italian one (`phone.spec.ts`). */

test.use({ viewport: { width: 390, height: 844 } });

test('the print sheet says the sheets and the instructions, and the table is still seen', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&esempio=corpetto');
  await page.getByTestId('mode-pattern').click();
  await page.getByTestId('print-open').click();
  await page.getByTestId('print-paper-a4').click();
  await expect(page.getByTestId('print-sheets')).toHaveText('You need 6 sheets.', { timeout: 30_000 });
  await expect(page.getByTestId('print-cover')).toHaveText('With the instructions, 8 pages.');
  await frames(page, 6);
  expect((await page.getByTestId('pattern-table').boundingBox())!.height).toBeGreaterThan(300);
  expect(errors).toEqual([]);
});
