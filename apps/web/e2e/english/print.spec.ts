import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import type { UiUpdate } from '../../src/generated';
import { boot, state } from '../helpers';

test('the PDF of an example is in English', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&esempio=gonna');
  const pattern = async () => ((await state(page)) as unknown as Pick<UiUpdate, 'pattern'>).pattern;
  await expect.poll(async () => (await state(page)).lines.curves.length, { timeout: 20_000 }).toBeGreaterThan(0);
  await page.getByTestId('mode-pattern').click();
  await page.getByTestId('print-open').click();
  await expect.poll(async () => (await pattern())?.pages?.sheets.length ?? 0, { timeout: 30_000 }).toBeGreaterThan(0);
  await page.getByTestId('print-title').fill('Skirt');
  const download = page.waitForEvent('download');
  await page.getByTestId('print-download').click();
  // With warnings the first tap only asks.
  if ((await page.getByTestId('print-download').getAttribute('data-armed')) === 'true') await page.getByTestId('print-download').click();
  const file = await download;
  expect(file.suggestedFilename()).toBe('skirt-42-a4.pdf');
  const text = readFileSync((await file.path())!).toString('latin1');
  expect(text).toContain('/Lang (en-GB)');
  expect(text).toContain('(Cut 1 on the fold)');
  expect(text).toContain('(grainline)');
  expect(text).not.toContain('(Tagliare 1 sulla piega)');
  expect(text).not.toContain('(drittofilo)');
  expect(errors).toEqual([]);
});
