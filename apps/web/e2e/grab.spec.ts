import { mkdirSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import type { DrapeView } from '../src/generated';
import { anchors, anchorsOff, boot, canvasBox, dispatch, frames, state, touch, type Pt } from './helpers';

/**
 * The cloth pulled with the mouse, with the core for real (D160): the skirt of the examples at rest is taken near the
 * hem and dragged. The view must not turn while the cloth is held, and must turn as always beside it.
 */
const SHOTS = new URL('../../../out/prove/M7/presa/', import.meta.url).pathname;

const drape = (page: Page) =>
  page.evaluate(() => ((window as unknown as { __mouE2E: { state(): { drape?: DrapeView } } }).__mouE2E.state().drape?.state.type ?? 'none'));

/** Where a landmark that the cloth does not move is seen: it moves only with the view. */
async function view(page: Page): Promise<Pt> {
  const at = (await anchors(page)).neckFront!;
  await anchorsOff(page);
  return at;
}

test('a drag on the skirt pulls it and leaves the view; released, it falls back to rest', async ({ page }) => {
  test.setTimeout(180_000);
  mkdirSync(SHOTS, { recursive: true });
  const errors = await boot(page, 'e2e=1&ripresa=no&esempio=gonna-ruota&addosso=si');
  await page.getByTestId('mode-body').click();
  await expect.poll(() => drape(page), { timeout: 120_000 }).toBe('still');
  await expect(page.getByTestId('worn-hint')).toHaveText('Trascina il tessuto per tirarlo.');

  const a = await anchors(page);
  await anchorsOff(page);
  const before = await view(page);
  const box = await canvasBox(page);
  // Below the hips by the height between waist and hips: on the front of the skirt.
  const waist = a.waistFront!;
  const on = { x: waist.x + 12, y: waist.y + (waist.y - a.neckFront!.y) * 0.95 };
  await page.mouse.move(on.x, on.y);
  await expect.poll(async () => (await state(page)).interaction.hover).toBe('cloth');
  await expect.poll(() => page.getByTestId('viewport-canvas').evaluate((c) => (c as HTMLElement).style.cursor)).toBe('grab');
  await page.screenshot({ path: `${SHOTS}prima.png` });

  // The right button and Alt turn the view from the cloth too: no closed hand, and the hint stays.
  const cursor = () => page.getByTestId('viewport-canvas').evaluate((c) => (c as HTMLElement).style.cursor);
  for (const how of ['right', 'alt'] as const) {
    await page.mouse.move(on.x, on.y);
    if (how === 'alt') await page.keyboard.down('Alt');
    await page.mouse.down({ button: how === 'right' ? 'right' : 'left' });
    for (let i = 1; i <= 6; i++) {
      await page.mouse.move(on.x + 6 * i, on.y);
      await frames(page, 1);
      expect(await cursor(), how).not.toBe('grabbing');
    }
    await page.mouse.up({ button: how === 'right' ? 'right' : 'left' });
    if (how === 'alt') await page.keyboard.up('Alt');
    const turned = await view(page);
    expect(Math.hypot(turned.x - before.x, turned.y - before.y), how).toBeGreaterThan(1);
    expect(await drape(page), how).toBe('still');
    await expect(page.getByTestId('worn-hint')).toBeVisible();
    await dispatch(page, { type: 'cameraView', view: 'front' });
    await frames(page, 2);
    expect(await view(page)).toEqual(before);
  }
  await page.mouse.move(on.x, on.y);
  await expect.poll(async () => (await state(page)).interaction.hover).toBe('cloth');

  const step = (await state(page)).history.step;
  await page.mouse.down();
  const seen = new Set<string>();
  for (let i = 1; i <= 45; i++) {
    await page.mouse.move(on.x + 3 * i, on.y - i);
    await frames(page, 1);
    seen.add(await drape(page));
  }
  expect([...seen]).toContain('falling');
  await frames(page, 60);
  expect(await drape(page)).toBe('falling');
  await page.mouse.wheel(0, 300);
  await frames(page, 2);
  await expect.poll(() => page.getByTestId('viewport-canvas').evaluate((c) => (c as HTMLElement).style.cursor)).toBe('grabbing');
  await page.screenshot({ path: `${SHOTS}durante.png` });
  expect(await view(page), 'the view while the cloth is held').toEqual(before);
  await page.mouse.up();
  await expect.poll(() => drape(page), { timeout: 60_000 }).toBe('still');
  await page.screenshot({ path: `${SHOTS}dopo.png` });
  expect(await view(page), 'the view after the release').toEqual(before);
  await expect(page.getByTestId('worn-hint')).toHaveCount(0);
  expect((await state(page)).history.step, 'nothing in the history').toBe(step);

  // Beside the garment the same drag turns the view, and the garment stays at rest.
  const off = { x: box.x + 30, y: box.y + box.height / 2 };
  await page.mouse.move(off.x, off.y);
  await expect.poll(async () => (await state(page)).interaction.hover).toBe('none');
  await page.mouse.down();
  await page.mouse.move(off.x + 80, off.y, { steps: 8 });
  await page.mouse.up();
  await frames(page, 4);
  expect(await drape(page)).toBe('still');
  const turned = await view(page);
  expect(Math.hypot(turned.x - before.x, turned.y - before.y)).toBeGreaterThan(2);
  expect(errors).toEqual([]);
});

test('a finger turns the view, one that rests first pulls the cloth, a second one lets go and takes the view', async ({ page }) => {
  test.setTimeout(180_000);
  const errors = await boot(page, 'e2e=1&ripresa=no&esempio=gonna-ruota&addosso=si');
  await page.getByTestId('mode-body').click();
  await expect.poll(() => drape(page), { timeout: 120_000 }).toBe('still');
  const a = await anchors(page);
  await anchorsOff(page);
  const before = await view(page);
  const waist = a.waistFront!;
  const on = { x: waist.x + 12, y: waist.y + (waist.y - a.neckFront!.y) * 0.95 };
  const cdp = await page.context().newCDPSession(page);
  // At once: the view, over the cloth as anywhere.
  await touch(cdp, 'touchStart', [{ ...on, id: 1 }]);
  for (let i = 1; i <= 8; i++) {
    await touch(cdp, 'touchMove', [{ x: on.x + 8 * i, y: on.y, id: 1 }]);
    await frames(page, 1);
  }
  await touch(cdp, 'touchEnd', []);
  await frames(page, 3);
  expect(await drape(page)).toBe('still');
  const turned = await view(page);
  expect(Math.hypot(turned.x - before.x, turned.y - before.y)).toBeGreaterThan(1);
  await dispatch(page, { type: 'cameraView', view: 'front' });
  await frames(page, 2);
  expect(await view(page)).toEqual(before);

  // Rested first: the cloth.
  await touch(cdp, 'touchStart', [{ ...on, id: 1 }]);
  await page.waitForTimeout(600);
  let at = on;
  for (let i = 1; i <= 20; i++) {
    at = { x: on.x + 3 * i, y: on.y - i };
    await touch(cdp, 'touchMove', [{ ...at, id: 1 }]);
    await frames(page, 1);
  }
  await expect.poll(() => drape(page)).toBe('falling');
  expect(await view(page), 'the view while one finger pulls').toEqual(before);
  const other = { x: at.x + 80, y: at.y };
  await touch(cdp, 'touchStart', [{ ...at, id: 1 }, { ...other, id: 2 }]);
  for (let i = 1; i <= 8; i++) {
    await touch(cdp, 'touchMove', [{ x: at.x + 5 * i, y: at.y, id: 1 }, { x: other.x + 5 * i, y: other.y, id: 2 }]);
    await frames(page, 1);
  }
  await touch(cdp, 'touchEnd', []);
  // Nothing holds the cloth any more: it comes to rest.
  await expect.poll(() => drape(page), { timeout: 60_000 }).toBe('still');
  const moved = await view(page);
  expect(moved.x - before.x, 'two fingers pan the view').toBeGreaterThan(20);
  expect(errors).toEqual([]);
});
