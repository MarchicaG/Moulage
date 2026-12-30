import { expect, test, type Page } from '@playwright/test';
import type { UiUpdate } from '../src/generated';
import { boot, frames } from './helpers';

/** The interface on a phone upright (390 x 844), with the core for real (M3-T08). */

test.use({ viewport: { width: 390, height: 844 } });

interface Hook {
  state(): Pick<UiUpdate, 'pieces' | 'pattern' | 'interaction'>;
}

const state = (page: Page) => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state());

async function settled(page: Page): Promise<void> {
  await expect
    .poll(
      async () => {
        const s = await state(page);
        const flat = s.pattern?.pieces ?? [];
        return flat.length === 2 && flat.every((p) => !p.stale && p.outline.count >= 3);
      },
      { timeout: 30_000 },
    )
    .toBe(true);
  await frames(page, 6);
}

/** Inside the window, whole. */
async function onScreen(page: Page, testid: string): Promise<void> {
  const box = (await page.getByTestId(testid).boundingBox())!;
  const view = page.viewportSize()!;
  expect(box, testid).not.toBeNull();
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.y).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(view.width + 0.5);
  expect(box.y + box.height).toBeLessThanOrEqual(view.height + 0.5);
}

test('the top bar is one row in every mode, with undo and redo in reach', async ({ page }) => {
  const errors = await boot(page);
  for (const mode of ['body', 'lines', 'pieces', 'pattern']) {
    await page.getByTestId(`mode-${mode}`).click();
    const bar = (await page.getByTestId('topbar').boundingBox())!;
    expect(bar.height, mode).toBeLessThan(64);
    for (const id of ['undo', 'redo', 'more']) {
      await onScreen(page, id);
      const b = (await page.getByTestId(id).boundingBox())!;
      expect(b.width, id).toBeGreaterThanOrEqual(44);
      expect(b.height, id).toBeGreaterThanOrEqual(44);
    }
  }
  // The examples and the views are in the sheet.
  await page.getByTestId('more').click();
  await expect(page.getByTestId('view-back')).toBeVisible();
  await expect(page.getByTestId('examples-corpetto')).toBeVisible();
  await page.getByTestId('view-back').click();
  await expect(page.getByTestId('more-sheet')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('the bodice: Corpo and Tavolo tabs, the selection travels, the print sheet is usable', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&esempio=corpetto');
  await expect.poll(async () => (await state(page)).pieces?.pieces.length ?? 0, { timeout: 20_000 }).toBe(2);
  await page.getByTestId('mode-pattern').click();
  await settled(page);

  // The table first, full height: both pieces on screen.
  await expect(page.getByTestId('tab-table')).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByTestId('viewport-canvas')).toBeHidden();
  for (const id of [0, 1]) await expect(page.getByTestId(`table-piece-${id}`)).toBeVisible();
  const table = (await page.getByTestId('pattern-table').boundingBox())!;
  expect(table.height).toBeGreaterThan(600);

  // One tap on a piece selects it.
  const fill = (await page.getByTestId('table-piece-0').locator('.pt-fill').boundingBox())!;
  await page.mouse.click(fill.x + fill.width / 2, fill.y + fill.height * 0.4);
  await expect.poll(async () => (await state(page)).interaction?.selection?.type).toBe('piece');
  const selected = (await state(page)).interaction!.selection!;

  // On the body tab and back: the selection and the view of the table are still there.
  await page.getByTestId('tab-body').click();
  await expect(page.getByTestId('viewport-canvas')).toBeVisible();
  await expect(page.getByTestId('pattern-table')).toBeHidden();
  await page.getByTestId('tab-table').click();
  await expect(page.getByTestId('pattern-table')).toBeVisible();
  expect((await state(page)).interaction!.selection).toEqual(selected);
  await expect(page.locator('[data-testid^="table-piece-"][data-selected="true"]')).toHaveCount(1);

  // The bar is one row; the details open from it.
  const bar = (await page.getByTestId('pattern-bar').boundingBox())!;
  expect(bar.height).toBeLessThanOrEqual(56);
  await page.getByTestId('pattern-details-toggle').click();
  await expect(page.getByTestId('pattern-details')).toBeVisible();
  await expect(page.getByTestId('pattern-legend-toggle')).toHaveCount(0);
  await page.getByTestId('pattern-details-toggle').click();

  // Print: A4, the sheets on the table, "Scarica il PDF" on screen, the table still seen.
  await page.getByTestId('print-open').click();
  await page.getByTestId('print-paper-a4').click();
  await expect(page.getByTestId('print-sheets')).not.toHaveText('');
  await frames(page, 6);
  await expect(page.getByTestId('print-sheets-layer')).toBeVisible();
  await onScreen(page, 'print-download');
  const shrunk = (await page.getByTestId('pattern-table').boundingBox())!;
  expect(shrunk.height).toBeGreaterThan(300);
  const sheet = (await page.getByTestId('print-bar').boundingBox())!;
  expect(sheet.height).toBeLessThan(844 * 0.53);
  const download = page.waitForEvent('download', { timeout: 30_000 });
  await page.getByTestId('print-download').click();
  expect((await download).suggestedFilename()).toMatch(/\.pdf$/);

  // From the body the print is one tap away: the table comes with its sheet open.
  await page.getByTestId('print-close').click();
  await expect(page.getByTestId('print-from-body')).toHaveCount(0);
  await page.getByTestId('tab-body').click();
  await onScreen(page, 'print-from-body');
  await page.getByTestId('print-from-body').click();
  await expect(page.getByTestId('tab-table')).toHaveAttribute('aria-selected', 'true');
  await onScreen(page, 'print-download');

  // Closed again: back to the body tab, the print preview stays with the table.
  await page.getByTestId('print-close').click();
  await page.getByTestId('tab-body').click();
  await expect(page.getByTestId('viewport-canvas')).toBeVisible();
  expect(errors).toEqual([]);
});
