import { expect, test, type CDPSession, type Page } from '@playwright/test';
import { CENTRE_BACK } from '../src/generated/constants';
import type { InteractionView, PatternView, PiecesView } from '../src/generated';
import { CENTRE_FRONT } from '../src/generated';
import { anchors, anchorsOff, boot, bootGolden, dispatch, frames, state, touch, type Pt, unfold } from './helpers';

/** A zip put, dragged, taken away and undone on the trousers of the examples (M8-T13), with the core for real. At the centre front it
 * comes with its fly, 16 cm long. */

interface Hook {
  state(): { pattern?: PatternView; interaction: InteractionView; pieces?: PiecesView };
}

/** The mouse on a desktop, a finger on a phone. */
interface Device {
  down(p: Pt): Promise<void>;
  move(p: Pt): Promise<void>;
  up(): Promise<void>;
}

const mouse = (page: Page): Device => ({
  down: async (p) => {
    await page.mouse.move(p.x, p.y);
    await page.mouse.down();
  },
  move: (p) => page.mouse.move(p.x, p.y),
  up: () => page.mouse.up(),
});

const finger = (cdp: CDPSession): Device => ({
  down: (p) => touch(cdp, 'touchStart', [{ ...p, id: 1 }]),
  move: (p) => touch(cdp, 'touchMove', [{ ...p, id: 1 }]),
  up: () => touch(cdp, 'touchEnd', []),
});

const zips = (page: Page) =>
  page.evaluate(() => {
    const p = (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern;
    return (p?.closures ?? []).map((c) => ({ curve: c.curve, cm: c.labelCm, asked: c.askedMm }));
  });

const cmOf = async (page: Page): Promise<number> => (await zips(page))[0]?.cm ?? 0;

async function ready(page: Page): Promise<void> {
  await page.waitForFunction(
    () => ((window as unknown as { __mouE2E: Hook }).__mouE2E.state().pieces?.pieces ?? []).some((p) => p.status.type === 'ok'),
    null,
    { timeout: 30_000 },
  );
}

async function openTable(page: Page): Promise<void> {
  await page.getByTestId('mode-pattern').click();
  await page.waitForFunction(
    () => {
      const p = (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern;
      return p !== undefined && p.pieces.length > 0 && p.pieces.every((q) => !q.stale && q.outline.count >= 3);
    },
    null,
    { timeout: 30_000 },
  );
  await frames(page, 8);
}

async function tap(page: Page, device: Device, at: Pt): Promise<void> {
  await device.down(at);
  await device.up();
  await frames(page, 2);
}

async function drag(page: Page, device: Device, from: Pt, by: Pt, during?: () => Promise<void>, release = true): Promise<void> {
  await device.down(from);
  for (let i = 1; i <= 8; i++) {
    await device.move({ x: from.x + (by.x * i) / 8, y: from.y + (by.y * i) / 8 });
    await frames(page, 1);
  }
  await frames(page, 2);
  await during?.();
  if (release) await device.up();
  await frames(page, 4);
}

const middle = async (page: Page, testid: string): Promise<Pt> => {
  const b = (await page.getByTestId(testid).first().boundingBox())!;
  return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
};

/** A point of the edge of a piece along `curve`, on screen: on the path itself, clear of the slider and the corners. */
const onEdge = (page: Page, curve: number, share: number): Promise<Pt> =>
  page.evaluate(
    ([curve, share]) => {
      const el = document.querySelector(`[data-hit="edge"][data-curve="${curve}"]`) as SVGPathElement;
      const p = el.getPointAtLength(el.getTotalLength() * share!).matrixTransform(el.getScreenCTM()!);
      return { x: p.x, y: p.y };
    },
    [curve, share] as const,
  );

async function onTheTable(page: Page, device: Device, name: string): Promise<void> {
  const errors = await bootGolden(page, 'pantaloni');
  await ready(page);
  await openTable(page);
  await expect(page.getByTestId('zip-row')).toHaveCount(0);

  await tap(page, device, await onEdge(page, CENTRE_FRONT, 0.6));
  const chip = page.getByTestId('zip-switch');
  await expect(chip).toHaveAttribute('aria-checked', 'false');
  await page.screenshot({ path: `test-results/zip-${name}-1-offer.png` });
  await chip.click();
  await expect(chip).toHaveAttribute('aria-checked', 'true');
  await expect.poll(() => cmOf(page)).toBe(16);
  await expect(page.getByTestId('zip-length')).toHaveText('16 cm');
  await frames(page, 6);
  await page.screenshot({ path: `test-results/zip-${name}-2-on.png` });

  // Shorter: the seam runs down the screen, and up is towards the waist.
  const sliders = page.locator('[data-hit="zip"]');
  await expect(sliders).not.toHaveCount(0);
  const id = (await sliders.first().getAttribute('data-testid'))!;
  await drag(page, device, await middle(page, id), { x: 0, y: -40 }, async () => {
    await expect(page.getByTestId('drag-readout')).toHaveText(/^\d+ cm$/);
    await page.screenshot({ path: `test-results/zip-${name}-3-drag.png` });
  });
  const short = await cmOf(page);
  expect(short).toBeLessThan(16);
  expect(short).toBeGreaterThan(0);
  await page.getByTestId('undo').click();
  await expect.poll(() => cmOf(page)).toBe(16);
  await page.getByTestId('redo').click();
  await expect.poll(() => cmOf(page)).toBe(short);

  // Esc gives the drag up and keeps the selection.
  await drag(page, device, await middle(page, id), { x: 0, y: 30 }, async () => {
    expect(await cmOf(page)).not.toBe(short);
    await page.keyboard.press('Escape');
    await frames(page, 3);
    expect(await cmOf(page)).toBe(short);
  });
  expect(await cmOf(page)).toBe(short);
  await expect(chip).toHaveAttribute('aria-checked', 'true');

  // Two taps on the slider take it away; Annulla puts it back.
  const at = await middle(page, id);
  await device.down(at);
  await device.up();
  await device.down(at);
  await device.up();
  await expect.poll(() => zips(page)).toEqual([]);
  await expect(chip).toHaveAttribute('aria-checked', 'false');
  await page.getByTestId('undo').click();
  await expect.poll(() => cmOf(page)).toBe(short);
  await chip.click();
  await expect.poll(() => zips(page)).toEqual([]);
  expect(errors).toEqual([]);
}

async function onTheBody(page: Page, device: Device, name: string): Promise<void> {
  const errors = await bootGolden(page, 'pantaloni');
  await ready(page);
  await page.getByTestId('mode-lines').click();
  await expect.poll(async () => (await state(page)).interaction.mode).toBe('lines');
  await dispatch(page, { type: 'cameraView', view: 'front' });
  await page.waitForTimeout(600);
  const a = await anchors(page);
  await anchorsOff(page);
  const [waist, crotch] = [a.waistFront!, a.crotch!];
  await tap(page, device, { x: waist.x, y: waist.y + (crotch.y - waist.y) * 0.6 });
  await expect(page.getByTestId('ctx-centre')).toBeVisible();
  const chip = page.getByTestId('zip-switch');
  await expect(chip).toHaveAttribute('aria-checked', 'false', { timeout: 10_000 });
  await page.screenshot({ path: `test-results/zip-${name}-1-centre.png` });
  await chip.click();
  await expect.poll(() => cmOf(page)).toBe(16);
  await expect(chip).toHaveAttribute('aria-checked', 'true');
  await frames(page, 6);
  await page.screenshot({ path: `test-results/zip-${name}-2-on.png` });

  // The slider is somewhere down the centre: where the core says it is under the pointer.
  let at: Pt | null = null;
  for (let y = crotch.y; y > waist.y && at === null; y -= 3) {
    await dispatch(page, { type: 'hover', xPx: 0, yPx: 0, device: 'mouse' });
    const box = (await page.getByTestId('viewport-canvas').boundingBox())!;
    await dispatch(page, { type: 'hover', xPx: waist.x - box.x, yPx: y - box.y, device: 'mouse' });
    await frames(page, 2);
    if ((await state(page)).interaction.hover === 'slider') at = { x: waist.x, y: y - 6 };
  }
  expect(at, 'the slider is on the centre').not.toBeNull();
  await drag(page, device, at!, { x: 0, y: -30 }, async () => {
    await expect(page.getByTestId('zip-drag')).toHaveText(/^Cerniera \d+ cm$/);
    await page.screenshot({ path: `test-results/zip-${name}-3-drag.png` });
  });
  const short = await cmOf(page);
  expect(short).toBeLessThan(16);
  await page.getByTestId('undo').click();
  await expect.poll(() => cmOf(page)).toBe(16);
  await device.down(at!);
  await device.up();
  await device.down(at!);
  await device.up();
  await expect.poll(() => zips(page)).toEqual([]);
  await page.getByTestId('undo').click();
  await expect.poll(() => cmOf(page)).toBe(16);
  expect(errors).toEqual([]);
}

test.describe('on a desktop', () => {
  test.use({ viewport: { width: 1440, height: 900 } });
  test('on the table', async ({ page }) => onTheTable(page, mouse(page), 'table'));
  test('on the body', async ({ page }) => onTheBody(page, mouse(page), 'body'));

  /** The side of the bodice (line 3) goes on into the side of the skirt (line 14): one gesture, two zips, one Annulla. */
  test('down the side of a dress, over the waist', async ({ page }) => {
    const errors = await boot(page, 'e2e=1&esempio=abito');
    await ready(page);
    await openTable(page);
    // A zip at the side alone would shut the wearer out: first one down the centre back.
    await dispatch(page, { type: 'setZip', curve: CENTRE_BACK, on: true, gesture: 9001 });
    await dispatch(page, { type: 'endGesture', gesture: 9001 });
    const sides = async () => (await zips(page)).filter((z) => z.curve !== CENTRE_BACK);
    await expect.poll(async () => (await zips(page)).length).toBe(1);
    const device = mouse(page);
    await tap(page, device, await onEdge(page, 3, 0.4));
    await unfold(page, 'zip-switch');
    await page.getByTestId('zip-switch').click();
    await expect.poll(async () => (await sides()).length).toBe(1);
    await expect(page.getByTestId('zip-help')).toContainText('Solo a sinistra');
    const slider = page.locator('[data-hit="zip"][data-curve="3"]').first();
    const id = (await slider.getAttribute('data-testid'))!;
    const before = await sides();
    await drag(page, device, await middle(page, id), { x: 0, y: 90 }, async () => {
      await page.screenshot({ path: 'test-results/zip-dress-1-drag.png' });
    });
    const after = await sides();
    expect(after.map((z) => z.curve)).toEqual([3, 14]);
    expect(after[0]!.asked).toBeNull();
    expect(after[0]!.cm).toBeGreaterThan(before[0]!.cm);
    await page.screenshot({ path: 'test-results/zip-dress-2-table.png' });
    await page.getByTestId('mode-lines').click();
    await dispatch(page, { type: 'selectPiece', id: 0 });
    await dispatch(page, { type: 'cameraView', view: 'front' });
    await dispatch(page, { type: 'cameraOrbit', dxPx: -90, dyPx: 0 });
    await page.waitForTimeout(800);
    await page.screenshot({ path: 'test-results/zip-dress-3-body.png' });
    await page.getByTestId('undo').click();
    await expect.poll(sides).toEqual(before);
    expect(errors).toEqual([]);
  });
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });
  test('on the table', async ({ page }) => onTheTable(page, finger(await page.context().newCDPSession(page)), 'phone-table'));
  test('on the body', async ({ page }) => onTheBody(page, finger(await page.context().newCDPSession(page)), 'phone-body'));
});
