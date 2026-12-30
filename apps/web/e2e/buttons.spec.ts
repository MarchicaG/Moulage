import { expect, test, type Page } from '@playwright/test';
import { CENTRE_FRONT } from '../src/generated/constants';
import type { InteractionView, PatternView } from '../src/generated';
import { bootGolden, frames } from './helpers';

/** The buttoned centre (M8), with the core for real: put on the centre front, its size changed, taken away by Annulla. */

interface Hook {
  state(): { pattern?: PatternView; interaction: InteractionView };
}

const core = (page: Page) => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state());
const sizes = async (page: Page) => [...new Set(((await core(page)).pattern?.laps ?? []).map((l) => l.buttonMm))];
const facing = '[data-testid^="table-extra-frontFacing-"]';

/** Taps the edge along the centre front, half way, on the table. */
async function tapCentre(page: Page): Promise<void> {
  const p = await page.evaluate((curve) => {
    const el = document.querySelector(`[data-hit="edge"][data-curve="${curve}"][data-testid^="edge-"]`) as SVGPathElement;
    const q = el.getPointAtLength(el.getTotalLength() * 0.5).matrixTransform(el.getScreenCTM()!);
    return { x: q.x, y: q.y };
  }, CENTRE_FRONT);
  await page.mouse.click(p.x, p.y);
}

async function onTheCentre(page: Page, shot: string): Promise<void> {
  const errors = await bootGolden(page, 'corpetto-piega');
  await page.getByTestId('mode-pattern').click();
  await expect.poll(async () => (await core(page)).pattern?.pieces.length ?? 0, { timeout: 30_000 }).toBeGreaterThan(1);
  await frames(page, 8);
  await tapCentre(page);
  await expect(page.getByTestId('centre-fold')).toHaveAttribute('aria-pressed', 'true');
  await page.getByTestId('centre-buttons').click();
  await expect(page.getByTestId('centre-buttons')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('.pt-lap')).not.toHaveCount(0);
  await expect(page.locator('.pt-lap-button')).not.toHaveCount(0);
  await expect(page.locator(facing)).not.toHaveCount(0);
  await expect.poll(() => sizes(page)).toEqual([15]);
  await frames(page, 8);
  await page.screenshot({ path: `test-results/buttons-${shot}.png` });
  await page.getByTestId('button-size-22').click();
  await expect.poll(() => sizes(page)).toEqual([22]);
  await page.getByTestId('undo').click();
  await expect.poll(() => sizes(page)).toEqual([15]);
  await page.getByTestId('undo').click();
  await expect(page.locator('.pt-lap')).toHaveCount(0);
  await expect(page.locator(facing)).toHaveCount(0);
  expect(errors).toEqual([]);
}

test.describe('on a desktop', () => {
  test.use({ viewport: { width: 1280, height: 800 } });
  test('buttons on the centre front', async ({ page }) => onTheCentre(page, '1280'));
});
test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });
  test('buttons on the centre front', async ({ page }) => onTheCentre(page, '390'));
});
