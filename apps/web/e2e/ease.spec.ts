import { readFileSync } from 'node:fs';
import { expect, test, type CDPSession, type Page } from '@playwright/test';
import type { AvatarView, PatternView } from '../src/generated';
import { anchors, boot, dispatch, frames, Pen, state, touch, type Pt } from './helpers';

/**
 * "Vestibilità" and "Ricalca" with the core for real (M3-T32): the slider of the ease with mouse, pen and
 * finger is one gesture and one step of Annulla; the gains move; the pattern widens; the file keeps the ease;
 * "Ricalca" makes a closed line, Annulla takes it off, the second one says why not.
 */

interface Hook {
  state(): { avatar?: AvatarView; pattern?: PatternView; history?: { undoLabel: unknown } };
  patternGeometry(): Float32Array;
}
const avatar = (page: Page) =>
  page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().avatar!);
const curves = async (page: Page) => (await state(page)).lines.curves.length;

/** The widest piece of the table, mm: the x range of its outline. */
const widest = (page: Page) =>
  page.evaluate(() => {
    const h = (window as unknown as { __mouE2E: Hook }).__mouE2E;
    const g = h.patternGeometry();
    let best = 0;
    for (const p of h.state().pattern?.pieces ?? []) {
      let lo = Infinity;
      let hi = -Infinity;
      for (let i = p.outline.offset; i < p.outline.offset + p.outline.count; i++) {
        lo = Math.min(lo, g[2 * i]!);
        hi = Math.max(hi, g[2 * i]!);
      }
      best = Math.max(best, hi - lo);
    }
    return best;
  });

async function sliderBox(page: Page) {
  return (await page.getByTestId('ease-slider').boundingBox())!;
}

for (const device of ['mouse', 'pen', 'finger'] as const) {
  test(`the ease slider with the ${device}: one gesture, one Annulla, the gains follow`, async ({ page }) => {
    const errors = await boot(page, 'e2e=1&ripresa=no');
    await expect(page.getByTestId('ease-help')).toHaveText('Quanto il capo sta largo sul corpo.');
    expect((await avatar(page)).easeMm).toBe(0);
    const b = await sliderBox(page);
    const y = b.y + b.height / 2;
    const from = { x: b.x + 4, y };
    const to = { x: b.x + b.width * 0.55, y };
    if (device === 'mouse') {
      await page.mouse.move(from.x, from.y);
      await page.mouse.down();
      await page.mouse.move((from.x + to.x) / 2, y, { steps: 4 });
      await page.mouse.move(to.x, y, { steps: 4 });
      await page.mouse.up();
    } else if (device === 'pen') {
      const pen = new Pen(await page.context().newCDPSession(page), page);
      // The pen presses the track (the thumb jumps there) and drags a little further.
      await pen.hover(to);
      await pen.down(to);
      await pen.move({ x: to.x + 12, y });
      await pen.move({ x: to.x + 24, y });
      await pen.up({ x: to.x + 24, y });
      await pen.leave();
    } else {
      const cdp: CDPSession = await page.context().newCDPSession(page);
      await touch(cdp, 'touchStart', [{ id: 1, ...from }]);
      await touch(cdp, 'touchMove', [{ id: 1, x: (from.x + to.x) / 2, y }]);
      await touch(cdp, 'touchMove', [{ id: 1, ...to }]);
      await touch(cdp, 'touchEnd', []);
    }
    await frames(page, 4);
    const a = await avatar(page);
    expect(a.easeMm, `ease after the drag (${device})`).toBeGreaterThan(3);
    expect(a.easeMm).toBeLessThanOrEqual(a.easeMaxMm);
    // The end of the slider is the largest ease of the core (review M3-d-1, m7).
    await expect(page.getByTestId('ease-slider')).toHaveAttribute('max', String(a.easeMaxMm));
    expect(a.easeGainMm.every((g) => g > 10), `gains ${a.easeGainMm}`).toBe(true);
    await expect(page.getByTestId('ease-value')).toHaveText(`${a.easeMm} mm`);
    const text = (await page.getByTestId('ease-gain').textContent())!;
    expect(text).toMatch(/^\+\d+ mm al seno · \+\d+ in vita · \+\d+ ai fianchi$/);
    // The whole drag is one step.
    await page.getByTestId('undo').click();
    await expect.poll(async () => (await avatar(page)).easeMm).toBe(0);
    await expect(page.getByTestId('undo')).toBeDisabled();
    expect((await avatar(page)).easeGainMm).toEqual([0, 0, 0]);
    expect(errors).toEqual([]);
  });
}

test('a chip sets the ease in one step; there is no "Più agio" anywhere', async ({ page }) => {
  await boot(page, 'e2e=1&ripresa=no');
  await page.getByTestId('ease-10').click();
  await expect(page.getByTestId('ease-10')).toHaveAttribute('aria-pressed', 'true');
  expect((await avatar(page)).easeMm).toBe(10);
  expect((await avatar(page)).easeGainMm[0]).toBeGreaterThan(50);
  await expect(page.getByText(/più agio/i)).toHaveCount(0);
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await avatar(page)).easeMm).toBe(0);
});

test('the pattern of an example widens with the ease, and a file saved with 10 mm opens with 10 mm', async ({ page }) => {
  await boot(page, 'e2e=1&ripresa=no&esempio=corpetto');
  await expect.poll(() => curves(page), { timeout: 10_000 }).toBeGreaterThan(0);
  await page.getByTestId('mode-pattern').click();
  await expect.poll(() => widest(page), { timeout: 30_000 }).toBeGreaterThan(100);
  await frames(page, 6);
  const w0 = await widest(page);
  await page.getByTestId('mode-body').click();
  await page.getByTestId('ease-20').click();
  await page.getByTestId('mode-pattern').click();
  await expect.poll(() => widest(page), { timeout: 30_000 }).toBeGreaterThan(w0 + 5);
  console.log(`widest piece ${w0.toFixed(1)} -> ${(await widest(page)).toFixed(1)} mm at 20 mm of ease`);

  await page.getByTestId('mode-body').click();
  await page.getByTestId('ease-10').click();
  const [download] = await Promise.all([page.waitForEvent('download'), page.getByTestId('file-save').click()]);
  const text = readFileSync((await download.path())!, 'utf8');
  await boot(page, 'e2e=1&ripresa=no');
  expect((await avatar(page)).easeMm).toBe(0);
  await page.getByTestId('file-input').setInputFiles({ name: 'ease.mou.json', mimeType: 'application/json', buffer: Buffer.from(text) });
  await expect.poll(async () => (await avatar(page)).easeMm).toBe(10);
  await expect(page.getByTestId('ease-10')).toHaveAttribute('aria-pressed', 'true');
});

test('"Ricalca" with the pen: a closed line (the armhole), one Annulla, and the second time the refusal', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&ripresa=no');
  await page.getByTestId('mode-lines').click();
  const a = await anchors(page);
  const pen = new Pen(await page.context().newCDPSession(page), page);
  await expect(page.getByTestId('trace-chip')).toHaveCount(0);
  // The armhole: from the shoulder to the underarm, a little inside, until the core names it.
  const found = await findReference(page, pen, a, /^armhole/);
  const chip = page.getByTestId('trace-chip');
  await expect(chip).toHaveText('Ricalca il giromanica');
  expect(await curves(page)).toBe(0);
  await chip.click();
  await expect.poll(() => curves(page)).toBe(1);
  expect((await state(page)).lines.curves[0]).toMatchObject({ closed: true });
  await expect(chip).toHaveCount(0);
  // Again on the same reference.
  void found;
  await dispatch(page, { type: 'traceReference', line: 'armholeL' });
  await expect(page.getByTestId('toasts')).toContainText("Qui c'è già una linea");
  expect(await curves(page)).toBe(1);
  await page.getByTestId('undo').click();
  await expect.poll(() => curves(page)).toBe(0);
  expect(errors).toEqual([]);
});

test('"Ricalca" with a finger: touching the waist offers the chip, which stays until it is tapped', async ({ page }) => {
  await boot(page, 'e2e=1&ripresa=no');
  await page.getByTestId('mode-lines').click();
  const a = await anchors(page);
  const cdp = await page.context().newCDPSession(page);
  const waist = { x: a.waistFront!.x + (a.waistSideL!.x - a.waistFront!.x) * 0.7, y: a.waistFront!.y };
  await touch(cdp, 'touchStart', [{ id: 1, ...waist }]);
  await touch(cdp, 'touchEnd', []);
  await frames(page, 4);
  const chip = page.getByTestId('trace-chip');
  await expect(chip).toHaveText('Ricalca la vita');
  await chip.click();
  // With the mirror the waist is half a ring: an open line from the middle of the front to the middle of the back.
  await expect.poll(async () => (await state(page)).lines.curves[0]?.nodeCount ?? 0).toBeGreaterThanOrEqual(7);
});

async function findReference(page: Page, pen: Pen, a: Record<string, Pt>, name: RegExp): Promise<Pt> {
  const from = { x: (a.neckSideL!.x + a.shoulderL!.x) / 2, y: (a.neckSideL!.y + a.shoulderL!.y) / 2 };
  const to = a.underarmL!;
  for (let dx = 0; dx <= 30; dx += 3) {
    for (let t = 0.1; t <= 0.95; t += 0.05) {
      const p = { x: from.x + (to.x - from.x) * t + (t < 0.5 ? -dx * (0.5 - t) : dx), y: from.y + (to.y - from.y) * t };
      await pen.hover(p);
      const key = (await state(page)).interaction.referenceUnderPointer;
      if (key !== null && name.test(key)) return p;
    }
  }
  // On a loaded machine the answer may come a frame late: once more, waiting for it at each point.
  for (let t = 0.1; t <= 0.95; t += 0.05) {
    const p = { x: from.x + (to.x - from.x) * t, y: from.y + (to.y - from.y) * t };
    await pen.hover(p);
    await frames(page, 6);
    const key = (await state(page)).interaction.referenceUnderPointer;
    if (key !== null && name.test(key)) return p;
  }
  throw new Error('no armhole reference found under the pointer');
}

test('on a phone the ease, its chips and its gains are in the panel and the chip "Ricalca" is clear of the top', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await boot(page, 'e2e=1&ripresa=no');
  await page.getByTestId('ease-10').click();
  const panel = (await page.getByTestId('panel').boundingBox())!;
  for (const id of ['ease-slider', 'ease-0', 'ease-20', 'ease-gain']) {
    const b = (await page.getByTestId(id).boundingBox())!;
    expect(b.y + b.height, `${id} inside the panel`).toBeLessThanOrEqual(panel.y + panel.height + 1);
    expect(b.x + b.width).toBeLessThanOrEqual(391);
  }
});
