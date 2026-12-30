import { expect, test, type Page } from '@playwright/test';
import type { DrapeView } from '../src/generated';
import { boot, frames } from './helpers';

/**
 * Another size with the garment on (M4-T23, D68), the core for real: the dress of the example
 * "Abito", worn and still, put on size 50 leaves `still` (the field of the new skin, the
 * garment on it), falls and is still again; Annulla brings the size of before back and the
 * garment, again, falls and is still. No other state on the way.
 */

const drape = (page: Page) =>
  page.evaluate(() => ((window as unknown as { __mouE2E: { state(): { drape?: DrapeView } } }).__mouE2E.state().drape?.state.type ?? 'none'));

/** The states of the drape seen until it is `still` again, each once in a row. */
async function untilStill(page: Page): Promise<string[]> {
  const seen: string[] = [];
  const start = Date.now();
  while (Date.now() - start < 120_000) {
    const now = await drape(page);
    if (seen[seen.length - 1] !== now) seen.push(now);
    if (now === 'still' && seen.length > 1) break;
    await frames(page, 2);
  }
  return seen;
}

test('another size with the dress on: it settles on the new body; Annulla, on the old one (M4-T23)', async ({ page }) => {
  test.setTimeout(300_000);
  const errors = await boot(page, 'e2e=1&esempio=abito');
  await page.getByTestId('mode-body').click();
  const pressed = page.locator('[data-testid^="size-"][aria-pressed="true"]');
  await expect(pressed).toHaveCount(1);
  const before = await pressed.getAttribute('data-testid');
  const other = before === 'size-50' ? 'size-46' : 'size-50';

  await page.getByTestId('worn-switch').click();
  await expect.poll(() => drape(page), { timeout: 120_000 }).toBe('still');

  await page.getByTestId(other).click();
  await expect(page.getByTestId(other)).toHaveAttribute('aria-pressed', 'true');
  const seen = await untilStill(page);
  console.log(`${before} → ${other}: ${seen.join(' → ')}`);
  expect(seen[0], 'the change wakes it').not.toBe('still');
  expect(seen.slice(-2), 'it falls, then it is still').toEqual(['falling', 'still']);
  expect(seen.filter((s) => !['preparing', 'falling', 'still'].includes(s)), 'no other state').toEqual([]);

  await page.getByTestId('undo').click();
  await expect(page.getByTestId(before!)).toHaveAttribute('aria-pressed', 'true');
  const back = await untilStill(page);
  console.log(`undo → ${before}: ${back.join(' → ')}`);
  expect(back[0], 'the undo wakes it').not.toBe('still');
  expect(back.slice(-2), 'it falls, then it is still').toEqual(['falling', 'still']);
  expect(back.filter((s) => !['preparing', 'falling', 'still'].includes(s)), 'no other state').toEqual([]);
  expect(errors).toEqual([]);
});
