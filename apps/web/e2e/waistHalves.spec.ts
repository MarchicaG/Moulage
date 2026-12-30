import { expect, test, type Page } from '@playwright/test';
import type { UiUpdate } from '../src/generated';
import { anchors, anchorsOff, boot, frames, type Pt } from './helpers';

/**
 * A waist drawn across a garment that has its pieces, with the real mouse and the chips a beginner uses: no half
 * goes. The bodice of the trial, with a seam at the side, and a garment without one, from the centre front to the
 * centre back.
 */

const state = (page: Page): Promise<UiUpdate> => page.evaluate(() => (window as unknown as { __mouE2E: { state(): UiUpdate } }).__mouE2E.state());

/** Moves the mouse until the core names `line` under it, then takes the chip that traces it. */
async function trace(page: Page, line: string, places: Pt[]): Promise<void> {
  const seen: unknown[] = [];
  for (const p of places) {
    await page.mouse.move(p.x, p.y);
    await frames(page, 3);
    const under = (await state(page)).interaction?.referenceUnderPointer;
    seen.push(under);
    if (under !== line) continue;
    await page.getByTestId('trace-chip').click();
    await frames(page, 4);
    return;
  }
  throw new Error(`${line} is not under the pointer: ${seen.join()}`);
}

const between = (a: Pt, b: Pt, t: number): Pt => ({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });
const around = (p: Pt): Pt[] => [0, -3, 3, -6, 6, -10, 10, -15, 15, -20, 20].map((d) => ({ x: p.x, y: p.y + d }));
const across = (p: Pt): Pt[] => [0, -3, 3, -6, 6, -10, 10, -15, 15, -20, 20].map((d) => ({ x: p.x + d, y: p.y }));

async function view(page: Page, side: string): Promise<Record<string, Pt>> {
  await page.getByTestId(`view-${side}`).click();
  await frames(page, 6);
  const at = await anchors(page);
  await anchorsOff(page);
  return at;
}

async function seed(page: Page, at: Pt): Promise<void> {
  await page.mouse.click(at.x, at.y);
  await frames(page, 6);
}

const areas = async (page: Page): Promise<number[]> => ((await state(page)).pieces?.pieces ?? []).filter((p) => p.status.type === 'ok').map((p) => p.areaMm2 / 100);
const sum = (all: number[]): number => all.reduce((a, b) => a + b, 0);

for (const { name, side, pieces } of [
  { name: 'with a side seam', side: true, pieces: 2 },
  { name: 'without a side seam', side: false, pieces: 1 },
]) {
  test(`a waist drawn on a garment leaves both its halves (${name})`, async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    const errors = await boot(page, 'e2e=1&ripresa=no&lang=en');
    await page.getByTestId('mode-lines').click();
    const f = await view(page, 'front');
    const waist = between(f.waistFront!, f.waistSideL!, 0.6);
    const hips = { x: waist.x, y: waist.y + (f.crotch!.y - f.waistFront!.y) * 0.72 };
    if (side) {
      await trace(page, 'neckBase', around({ x: f.neckFront!.x + 4, y: f.neckFront!.y }));
      await trace(page, 'shoulderLineL', around(between(f.neckSideL!, f.shoulderL!, 0.5)));
      await trace(page, 'armholeL', across(between(f.shoulderL!, f.underarmL!, 0.5)));
    } else {
      await trace(page, 'bust', around(between({ x: f.waistFront!.x, y: f.bustApexL!.y }, f.bustApexL!, 0.5)));
    }
    await trace(page, 'hips', around(hips));
    if (side) {
      const l = await view(page, 'left');
      await trace(page, 'sideL', across({ x: l.crotch!.x, y: l.crotch!.y + (l.crotch!.y - l.waistSideL!.y) * 0.3 }));
    }

    await page.getByTestId('mode-pieces').click();
    const front = await view(page, 'front');
    await seed(page, between(front.waistFront!, front.waistSideL!, 0.5));
    if (side) {
      const back = await view(page, 'back');
      await seed(page, between(back.waistBack!, back.waistSideL!, 0.5));
    }
    await expect.poll(async () => (await areas(page)).length).toBe(pieces);
    const whole = await areas(page);

    await page.getByTestId('mode-lines').click();
    await view(page, 'front');
    await trace(page, 'waist', around(waist));
    await page.getByTestId('mode-pieces').click();
    await expect.poll(async () => (await areas(page)).length).toBe(2 * pieces);
    const halves = await areas(page);
    expect(Math.abs(sum(halves) - sum(whole)), `${whole.map(Math.round).join()} -> ${halves.map(Math.round).join()} cm2`).toBeLessThan(0.02 * sum(whole));
    await expect(page.getByTestId('pieces-panel').locator('.piece-area')).toHaveCount(2 * pieces);
    await frames(page, 8);
    await page.screenshot({ path: `test-results/waist-${side ? 'side' : 'tube'}.png` });
    await page.getByTestId('mode-pattern').click();
    await expect.poll(async () => (await state(page)).pattern?.pieces.length, { timeout: 20_000 }).toBe(2 * pieces);

    // The line taken away, with its button: the pieces are those of before.
    await page.getByTestId('mode-lines').click();
    await frames(page, 4);
    // Between two of its points, which are taken before the line.
    const on = between(f.waistFront!, f.waistSideL!, 0.26);
    await page.mouse.click(on.x, on.y);
    await frames(page, 4);
    const lines = (await state(page)).lines?.curves.length ?? 0;
    await page.getByTestId('ctx-delete').click();
    await expect.poll(async () => (await state(page)).lines?.curves.length).toBe(lines - 1);
    await page.getByTestId('mode-pieces').click();
    await expect.poll(async () => ((await state(page)).pieces?.pieces ?? []).length).toBe(pieces);
    expect(Math.abs(sum(await areas(page)) - sum(whole))).toBeLessThan(0.02 * sum(whole));
    expect(errors).toEqual([]);
  });
}
