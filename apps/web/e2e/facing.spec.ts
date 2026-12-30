import { expect, test, type Page } from '@playwright/test';
import type { InteractionView, PatternView } from '../src/generated';
import { bootGolden, frames, type Pt, unfold } from './helpers';

/** The facing of a border (M8), with the core for real: put, taken away, undone; at the waist one choice with the waistband. */

interface Hook {
  state(): { pattern?: PatternView; interaction: InteractionView };
}

const core = (page: Page) => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state());
const facings = async (page: Page) => ((await core(page)).pattern?.facings ?? []).map((f) => [f.widthMm, f.problem] as const);
const bands = async (page: Page) => (await core(page)).pattern?.bands?.length ?? 0;
const pieceOfFacing = '[data-testid^="table-extra-facing-"]';

async function openTable(page: Page, golden: string): Promise<string[]> {
  const errors = await bootGolden(page, golden);
  await page.getByTestId('mode-pattern').click();
  await expect.poll(async () => (await core(page)).pattern?.faceable?.length ?? 0, { timeout: 30_000 }).toBeGreaterThan(0);
  await frames(page, 8);
  return errors;
}

/** Taps the edge of line `curve` half way, on the table. */
async function tapEdge(page: Page, curve: number): Promise<void> {
  const p: Pt = await page.evaluate((curve) => {
    const el = document.querySelector(`[data-hit="edge"][data-curve="${curve}"][data-testid^="edge-"]`) as SVGPathElement;
    const p = el.getPointAtLength(el.getTotalLength() * 0.5).matrixTransform(el.getScreenCTM()!);
    return { x: p.x, y: p.y };
  }, curve);
  await page.mouse.click(p.x, p.y);
}

test.use({ viewport: { width: 1440, height: 900 } });

test('one tap puts the facing, one Annulla takes it away', async ({ page }) => {
  const errors = await openTable(page, 'corpetto-piega');
  const curve = (await core(page)).pattern!.faceable![0]!;
  await expect(page.getByTestId('collar-row')).toHaveCount(0);
  await tapEdge(page, curve);
  // On a neckline it is one of three finishes.
  const chip = page.getByTestId('finish-facing');
  await expect(chip).toHaveAttribute('aria-pressed', 'false');

  await chip.click();
  await expect(chip).toHaveAttribute('aria-pressed', 'true');
  await expect.poll(() => facings(page)).toEqual([[60, null]]);
  await expect(page.locator(pieceOfFacing)).not.toHaveCount(0);
  // The front is cut on the fold, and says so; the back is not.
  await expect(page.locator('[data-testid^="extra-fold-facing-"]')).toHaveCount(1);
  await expect(page.locator('[data-testid^="seam-label-facing-"]')).not.toHaveCount(0);
  await expect(page.getByTestId('collar-help')).toContainText('Larga 6 cm.');
  await frames(page, 6);
  await page.screenshot({ path: 'test-results/facing-1-on.png' });

  await page.getByTestId('undo').click();
  await expect(page.locator(pieceOfFacing)).toHaveCount(0);
  await expect(chip).toHaveAttribute('aria-pressed', 'false');
  expect(errors).toEqual([]);
});

test('at the waist the facing and the waistband are one choice, one step of Annulla', async ({ page }) => {
  const errors = await openTable(page, 'pantaloni');
  const curve = (await core(page)).pattern!.waist![0]!;
  await tapEdge(page, curve);
  const band = page.getByTestId('band-switch');
  const facing = page.getByTestId('facing-switch');
  await unfold(page, 'facing-switch');
  await band.click();
  await expect.poll(() => bands(page)).toBe(1);
  await expect(facing).toHaveAttribute('aria-checked', 'false');

  await facing.click();
  await expect(facing).toHaveAttribute('aria-checked', 'true');
  await expect(band).toHaveAttribute('aria-checked', 'false');
  await expect.poll(() => bands(page)).toBe(0);
  await expect.poll(async () => (await facings(page)).length).toBe(1);
  await frames(page, 6);
  await page.screenshot({ path: 'test-results/facing-2-waist.png' });
  await page.getByTestId('undo').click();
  await expect.poll(() => bands(page)).toBe(1);
  await expect.poll(async () => (await facings(page)).length).toBe(0);

  // And the other way round: the waistband takes the place of the facing.
  await facing.click();
  await band.click();
  await expect.poll(() => bands(page)).toBe(1);
  await expect.poll(async () => (await facings(page)).length).toBe(0);
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await facings(page)).length).toBe(1);
  await expect.poll(() => bands(page)).toBe(0);
  expect(errors).toEqual([]);
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });
  test('the two switches of the waist do not overlap', async ({ page }) => {
    const errors = await openTable(page, 'pantaloni');
    await tapEdge(page, (await core(page)).pattern!.waist![0]!);
    await unfold(page, 'facing-switch');
    // Side by side on one row, whole on the screen.
    const a = (await page.getByTestId('band-switch').boundingBox())!;
    const b = (await page.getByTestId('facing-switch').boundingBox())!;
    expect(Math.abs(a.y - b.y)).toBeLessThan(2);
    expect(a.x + a.width).toBeLessThanOrEqual(b.x);
    expect(b.x + b.width).toBeLessThanOrEqual(390);
    await page.screenshot({ path: 'test-results/facing-3-phone.png' });
    expect(errors).toEqual([]);
  });
});
