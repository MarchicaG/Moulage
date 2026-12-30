import { expect, test } from '@playwright/test';
import { boot } from './helpers';

// The language of the visit (M9): `?lang=en` over the one chosen before. The switch has its own specs.
test('?lang=en shows the top bar, the views and the measurements in English', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&lang=en');
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await expect(page.getByTestId('mode-body')).toHaveText('Body');
  await expect(page.getByTestId('mode-pattern')).toHaveText('Pattern');
  await expect(page.getByRole('heading', { name: 'Measurements' })).toBeVisible();
  await expect(page.getByText('Underbust', { exact: true })).toBeVisible();
  await expect(page.getByTestId('view-front')).toHaveText('Front');
  await expect(page.getByTestId('view-front')).toHaveAttribute('title', 'Front view; again for the whole body');
  expect(errors).toEqual([]);
});

test('without it the language is the one chosen before', async ({ page }) => {
  await boot(page);
  await expect(page.locator('html')).toHaveAttribute('lang', 'it');
  await expect(page.getByTestId('mode-pattern')).toHaveText('Cartamodello');
});
