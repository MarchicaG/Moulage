import { expect, test, type CDPSession, type Page } from '@playwright/test';
import type { InteractionView, PatternView } from '../src/generated';
import { anchors, anchorsOff, bootGolden, dispatch, frames, touch, type Pt } from './helpers';

/** The waistband of the trousers of the examples (M8-T18), with the core for real: put, dragged, taken away, undone; on the table and on the body. */

interface Hook {
  state(): { pattern?: PatternView; interaction: InteractionView };
}

const core = (page: Page) => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state());
const heights = async (page: Page): Promise<number[]> => ((await core(page)).pattern?.bands ?? []).map((b) => b.heightMm);

type Tap = (p: Pt) => Promise<void>;
const click =
  (page: Page): Tap =>
  (p) =>
    page.mouse.click(p.x, p.y);
const finger =
  (cdp: CDPSession): Tap =>
  async (p) => {
    await touch(cdp, 'touchStart', [{ ...p, id: 1 }]);
    await touch(cdp, 'touchEnd', []);
  };

async function openTable(page: Page): Promise<string[]> {
  const errors = await bootGolden(page, 'pantaloni');
  await page.getByTestId('mode-pattern').click();
  await expect.poll(async () => (await core(page)).pattern?.waist?.length ?? 0, { timeout: 30_000 }).toBeGreaterThan(0);
  await frames(page, 8);
  return errors;
}

/** A point on the waist, on screen, clear of the corners. */
const onWaist = (page: Page, curve: number): Promise<Pt> =>
  page.evaluate((curve) => {
    const el = document.querySelector(`[data-hit="edge"][data-curve="${curve}"][data-testid^="edge-"]`) as SVGPathElement;
    const p = el.getPointAtLength(el.getTotalLength() * 0.5).matrixTransform(el.getScreenCTM()!);
    return { x: p.x, y: p.y };
  }, curve);

/** The slider dragged from where it is to `share` of its way, in steps; `during` with the finger still down. */
async function dragTo(page: Page, share: number, during: () => Promise<void>): Promise<void> {
  const b = (await page.getByTestId('band-slider').boundingBox())!;
  const value = Number(await page.getByTestId('band-slider').inputValue());
  const x = (s: number) => b.x + 8 + (b.width - 16) * s;
  const y = b.y + b.height / 2;
  await page.mouse.move(x((value - 20) / 60), y);
  await page.mouse.down();
  for (let i = 1; i <= 8; i++) {
    await page.mouse.move(x((value - 20) / 60 + ((share - (value - 20) / 60) * i) / 8), y);
    await frames(page, 1);
  }
  await during();
  await page.mouse.up();
  await frames(page, 4);
}

/** Nothing of the row leaves the window or lies over another part of it. */
async function rowFits(page: Page): Promise<void> {
  const { boxes, width } = await page.evaluate(() => ({
    boxes: [...document.querySelector('[data-testid="band-row"]')!.children].map((e) => {
      const r = e.getBoundingClientRect();
      return [r.left, r.top, r.right, r.bottom] as const;
    }),
    width: window.innerWidth,
  }));
  for (const [i, a] of boxes.entries()) {
    expect(a[0]).toBeGreaterThanOrEqual(0);
    expect(a[2]).toBeLessThanOrEqual(width);
    for (const b of boxes.slice(i + 1)) expect(a[2] <= b[0] + 1 || b[2] <= a[0] + 1 || a[3] <= b[1] + 1 || b[3] <= a[1] + 1).toBe(true);
  }
}

async function onTheTable(page: Page, tap: Tap, name: string): Promise<void> {
  const errors = await openTable(page);
  const curve = (await core(page)).pattern!.waist![0]!;
  await expect(page.getByTestId('band-row')).toHaveCount(0);
  await tap(await onWaist(page, curve));
  const chip = page.getByTestId('band-switch');
  await expect(chip).toHaveAttribute('aria-checked', 'false');
  await expect(page.getByTestId('zip-row')).toHaveCount(0);
  await page.screenshot({ path: `test-results/band-${name}-1-offer.png` });

  await chip.click();
  await expect(chip).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByTestId('band-height')).toHaveText('4 cm');
  await expect(page.getByTestId('band-help')).toHaveText(/^Trascina per l’altezza\. Gira \d+ cm, più 3 cm per il bottone\.$/);
  await expect(page.locator('[data-testid^="table-extra-"]')).toHaveCount(1);
  await expect(page.locator('[data-testid^="extra-notches-"]')).toHaveCount(1);
  await expect(page.locator('[data-testid^="seam-label-band-"]')).not.toHaveCount(0);
  await frames(page, 6);
  await rowFits(page);
  await page.screenshot({ path: `test-results/band-${name}-2-on.png` });

  const wide = async () => (await page.locator('[data-testid^="table-extra-"] .pt-fill').boundingBox())!.width;
  const before = await wide();
  await dragTo(page, 5 / 6, async () => {
    // Under the finger, before it is let go.
    await expect(page.getByTestId('band-height')).toHaveText('7 cm');
    expect(await heights(page)).toEqual([70]);
    await expect.poll(wide).toBeGreaterThan(before);
    await page.screenshot({ path: `test-results/band-${name}-3-drag.png` });
  });
  await page.getByTestId('undo').click();
  await expect.poll(() => heights(page)).toEqual([40]);
  await page.getByTestId('redo').click();
  await expect.poll(() => heights(page)).toEqual([70]);

  // With nothing selected, a tap on the piece of the band brings its switch back.
  await dispatch(page, { type: 'deselect' });
  await expect(page.getByTestId('band-row')).toHaveCount(0);
  const strip = (await page.locator('[data-testid^="table-extra-"] .pt-fill').boundingBox())!;
  await tap({ x: strip.x + strip.width * 0.25, y: strip.y + strip.height * 0.2 });
  await expect(chip).toHaveAttribute('aria-checked', 'true');

  await chip.click();
  await expect(chip).toHaveAttribute('aria-checked', 'false');
  await expect(page.locator('[data-testid^="table-extra-"]')).toHaveCount(0);
  await page.getByTestId('undo').click();
  await expect.poll(() => heights(page)).toEqual([70]);
  await page.getByTestId('undo').click();
  await page.getByTestId('undo').click();
  await expect.poll(() => heights(page)).toEqual([]);
  expect(errors).toEqual([]);
}

/** In Linee the waist tapped on the body has the same switch, and what it says follows the document. */
async function onTheBody(page: Page, tap: Tap, name: string): Promise<void> {
  const errors = await bootGolden(page, 'pantaloni');
  await page.getByTestId('mode-lines').click();
  await dispatch(page, { type: 'cameraView', view: 'front' });
  await page.waitForTimeout(600);
  // Closer, as whoever works on a line does: from afar its nodes are a finger apart.
  const far = (await anchors(page)).waistFront!;
  const canvas = (await page.getByTestId('viewport-canvas').boundingBox())!;
  for (let i = 0; i < 7; i++) await dispatch(page, { type: 'cameraZoom', factor: 1.5, xPx: far.x - canvas.x, yPx: far.y - canvas.y });
  await page.waitForTimeout(600);
  const waist = (await anchors(page)).waistFront!;
  await anchorsOff(page);
  const chip = page.getByTestId('band-switch');
  // The line is near the waist of the body, between the node on the centre and the one on the side.
  for (const dx of [36, 44, 28, 52, 60, 68]) {
    for (let dy = -16; dy <= 24 && (await core(page)).interaction.selection?.type !== 'curve'; dy += 4) {
      await tap({ x: waist.x + dx, y: waist.y + dy });
      await frames(page, 3);
    }
  }
  await expect(chip).toHaveAttribute('aria-checked', 'false', { timeout: 10_000 });
  await chip.click();
  await expect(page.getByTestId('band-height')).toHaveText('4 cm');
  await frames(page, 6);
  await rowFits(page);
  await page.screenshot({ path: `test-results/band-${name}-4-body.png` });
  await dragTo(page, 0.25, async () => {
    await expect(page.getByTestId('band-height')).toHaveText('3,5 cm');
  });
  await page.getByTestId('undo').click();
  await expect(page.getByTestId('band-height')).toHaveText('4 cm');
  await page.getByTestId('undo').click();
  await expect(chip).toHaveAttribute('aria-checked', 'false');
  expect(errors).toEqual([]);
}

test.describe('on a desktop', () => {
  test.use({ viewport: { width: 1440, height: 900 } });
  test('on the table', async ({ page }) => onTheTable(page, click(page), 'desktop'));
  test('on the body', async ({ page }) => onTheBody(page, click(page), 'desktop'));

  test('a refusal says why, in words', async ({ page }) => {
    const errors = await openTable(page);
    const hem = (await core(page)).pattern!.pieces.flatMap((p) => p.edges).find((e) => e.hem)!.curve;
    await dispatch(page, { type: 'edit', edit: { type: 'setBand', curve: hem, mm: 40 }, gesture: null });
    await expect.poll(async () => (await core(page)).pattern?.bands?.[0]?.problem ?? null).toBe('notAround');
    await tap(page, hem);
    await expect(page.getByTestId('band-help')).toHaveText('Questo bordo non fa il giro del corpo: per il cinturino serve la vita di un capo intero.');
    await expect(page.getByTestId('band-slider')).toHaveCount(0);
    await expect(page.getByTestId('ready-line')).toHaveText('Pronto per la stampa');
    expect(errors).toEqual([]);
  });
});

const tap = async (page: Page, curve: number): Promise<void> => {
  const p = await onWaist(page, curve);
  await page.mouse.click(p.x, p.y);
};

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });
  test('on the table', async ({ page }) => onTheTable(page, finger(await page.context().newCDPSession(page)), 'phone'));
  test('on the body', async ({ page }) => onTheBody(page, finger(await page.context().newCDPSession(page)), 'phone'));
});
