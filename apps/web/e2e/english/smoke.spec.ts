import { expect, test } from '@playwright/test';
import { boot } from '../helpers';

// English also in a browser set to Italian: the language is a choice of the app (M9).
test.use({ locale: 'it-IT' });

test('starts in English at the first visit, with no errors, and every mode opens', async ({ page }) => {
  const errors = await boot(page);
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  for (const [mode, name] of [['lines', 'Lines'], ['pieces', 'Pieces'], ['pattern', 'Pattern'], ['body', 'Body']] as const) {
    await expect(page.getByTestId(`mode-${mode}`)).toHaveText(name);
    await page.getByTestId(`mode-${mode}`).click();
    await expect(page.getByTestId(`mode-${mode}`)).toHaveAttribute('aria-pressed', 'true');
  }
  await expect(page.getByRole('heading', { name: 'Measurements' })).toBeVisible();
  expect(errors).toEqual([]);
});
