import { expect, test, type Page } from '@playwright/test';
import { anchors, bodyPixels, boot, canvasCenter, frames, Pen, state, touch, type Pt } from './helpers';

/** Mode Linee, the anchors on, and a pen driven through the DevTools protocol. */
async function setup(page: Page) {
  const errors = await boot(page);
  await page.getByTestId('mode-lines').click();
  await expect.poll(async () => (await state(page)).interaction.mode).toBe('lines');
  const a = await anchors(page);
  const pen = new Pen(await page.context().newCDPSession(page), page);
  return { errors, a, pen };
}

/**
 * The princess line in two gestures: shoulder to the waist under the bust point, then a bend
 * onto the bust point. Returns the snap labels the chip showed at the three reference points.
 */
async function drawPrincess(page: Page, pen: Pen, a: Record<string, Pt>) {
  // The shoulder tip is on the silhouette (hidden from the front): the middle of the shoulder line is not.
  const shoulder = { x: (a.neckSideL!.x + a.shoulderL!.x) / 2, y: (a.neckSideL!.y + a.shoulderL!.y) / 2 };
  const apex = a.bustApexL!;
  const waist = { x: apex.x, y: a.waistFront!.y };
  const chip = page.getByTestId('snap-chip');

  await pen.hover(shoulder);
  await expect(chip).toContainText('Spalla');
  // The side point of the waist is a few px away at full body: the line wins until the pen is on the point.
  await pen.hover(waist);
  await expect(chip).toHaveText('Linea della vita');
  await pen.hover(apex);
  await expect(chip).toContainText('seno');

  const seen = await pen.stroke(shoulder, waist);
  expect(seen[0], 'snap at the start').toMatch(/shoulder/i);
  expect(seen.at(-1), 'snap at the end').toBe('refLine:waist');
  let s = await state(page);
  expect(s.lines.curves).toHaveLength(1);
  expect(s.lines.curves[0]).toMatchObject({ kind: 'spline', nodeCount: 2 });

  // Grab the curve where the core says it is: hover until `hover` is `curve`, far from the bust point.
  let grab: Pt | null = null;
  for (let t = 0.3; t <= 0.7 && grab === null; t += 0.05) {
    for (const off of [0, -5, 5, -10, 10]) {
      const p = { x: shoulder.x + (waist.x - shoulder.x) * t + off, y: shoulder.y + (waist.y - shoulder.y) * t };
      await pen.hover(p);
      if ((await state(page)).interaction.hover === 'curve' && Math.hypot(p.x - apex.x, p.y - apex.y) > 20) {
        grab = p;
        break;
      }
    }
  }
  expect(grab, 'a point where the pen hovers the curve').not.toBeNull();
  const bend = await pen.pull(grab!, apex);
  expect(bend.at(-1), 'snap at the bust point').toBe('landmark:bustApexL');
  s = await state(page);
  expect(s.lines.curves).toHaveLength(1);
  expect(s.lines.curves[0]).toMatchObject({ kind: 'spline', nodeCount: 3 });
  return seen;
}

test('princess line with the pen: two gestures, three nodes, snap chip, two undo steps', async ({ page }) => {
  const { errors, a, pen } = await setup(page);
  await drawPrincess(page, pen, a);

  await page.getByTestId('undo').click();
  await expect.poll(async () => (await state(page)).lines.curves[0]?.nodeCount).toBe(2);
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await state(page)).lines.curves.length).toBe(0);
  await expect(page.getByTestId('undo')).toBeDisabled();
  expect(errors).toEqual([]);
});

test('after the princess line a size change keeps the curve and brings it up to date', async ({ page }) => {
  const { errors, a, pen } = await setup(page);
  await drawPrincess(page, pen, a);
  const before = (await state(page)).lines.curves[0]!.lengthMm;
  await page.getByTestId('mode-body').click(); // the size chips live in the body panel
  await page.getByTestId('size-54').click();
  await expect(page.getByTestId('size-54')).toHaveAttribute('aria-pressed', 'true');
  await expect.poll(async () => (await state(page)).lines.curves[0]?.stale, { timeout: 5000 }).toBe(false);
  const after = (await state(page)).lines.curves;
  expect(after).toHaveLength(1);
  expect(after[0]!.nodeCount).toBe(3);
  expect(after[0]!.lengthMm, 'longer on the bigger body').toBeGreaterThan(before);
  expect(errors).toEqual([]);
});

test.describe('touch navigation', () => {
  test.use({ hasTouch: true });

  test('two fingers pinch the camera (zoom) and change the silhouette', async ({ page }) => {
    const errors = await boot(page);
    const cdp = await page.context().newCDPSession(page);
    const c = await canvasCenter(page);
    await frames(page, 4);
    const before = await bodyPixels(page);
    await touch(cdp, 'touchStart', [
      { x: c.x - 30, y: c.y, id: 1 },
      { x: c.x + 30, y: c.y, id: 2 },
    ]);
    for (let i = 1; i <= 8; i++) {
      await touch(cdp, 'touchMove', [
        { x: c.x - 30 - i * 15, y: c.y, id: 1 },
        { x: c.x + 30 + i * 15, y: c.y, id: 2 },
      ]);
      await frames(page, 1);
    }
    await touch(cdp, 'touchEnd', []);
    await frames(page, 6);
    const after = await bodyPixels(page);
    expect(after, `${after} px against ${before} px`).not.toBe(before);
    expect(errors).toEqual([]);
  });

  test('a finger after a pen orbits and does not draw', async ({ page }) => {
    const errors = await boot(page);
    await page.getByTestId('mode-lines').click();
    await expect.poll(async () => (await state(page)).interaction.mode).toBe('lines');
    const cdp = await page.context().newCDPSession(page);
    const pen = new Pen(cdp, page);
    const c = await canvasCenter(page);
    await pen.hover(c); // a pen has been seen
    await pen.leave(); // and it left: fingers count again, as navigation
    const before = await bodyPixels(page);
    await touch(cdp, 'touchStart', [{ x: c.x, y: c.y, id: 1 }]);
    for (let i = 1; i <= 8; i++) {
      await touch(cdp, 'touchMove', [{ x: c.x + i * 20, y: c.y + i * 4, id: 1 }]);
      await frames(page, 1);
    }
    await touch(cdp, 'touchEnd', []);
    await frames(page, 6);
    expect((await state(page)).lines.curves, 'nothing was drawn').toHaveLength(0);
    expect(await bodyPixels(page), 'the view orbited').not.toBe(before);
    expect(errors).toEqual([]);
  });
});

test('while the pen drags a line a tap on Undo does nothing, and one Undo removes the line afterwards', async ({ page }) => {
  const { errors, a, pen } = await setup(page);
  const from = { x: (a.neckSideL!.x + a.shoulderL!.x) / 2, y: (a.neckSideL!.y + a.shoulderL!.y) / 2 };
  const to = { x: a.bustApexL!.x, y: a.waistFront!.y };
  const mid = { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 };

  // A first line, so Undo is enabled before the gesture.
  await pen.stroke(from, to);
  await expect.poll(async () => (await state(page)).lines.curves.length).toBe(1);

  const second = { x: from.x - 40, y: from.y + 10 };
  const secondEnd = { x: to.x - 40, y: to.y - 20 };
  await pen.hover(second);
  await pen.down(second);
  await pen.move(mid);
  await frames(page, 2);
  await expect.poll(async () => (await state(page)).interaction.gestureActive).toBe(true);
  const undo = page.getByTestId('undo');
  await expect(undo).toBeDisabled();
  const before = (await state(page)).lines.curves.length;
  // The palm lands on "Undo": a touch with its own id, the pen still down.
  const box = (await undo.boundingBox())!;
  const cdp = await page.context().newCDPSession(page);
  await touch(cdp, 'touchStart', [{ id: 7, x: box.x + box.width / 2, y: box.y + box.height / 2 }]);
  await touch(cdp, 'touchEnd', []);
  await undo.click({ force: true }).catch(() => undefined);
  await frames(page, 2);
  expect((await state(page)).lines.curves.length).toBe(before);
  expect((await state(page)).interaction.gestureActive).toBe(true);

  await pen.move(secondEnd);
  await pen.up(secondEnd);
  await expect.poll(async () => (await state(page)).interaction.gestureActive).toBe(false);
  const drawn = (await state(page)).lines.curves.length;
  await undo.click();
  await expect.poll(async () => (await state(page)).lines.curves.length).toBe(drawn - 1);
  expect(errors).toEqual([]);
});

test('the Pezzi mode opens with its hint and no piece yet', async ({ page }) => {
  const errors = await boot(page);
  await page.getByTestId('mode-pieces').click();
  await expect.poll(async () => (await state(page)).interaction.mode).toBe('pieces');
  await expect(page.getByTestId('pieces-panel')).toBeVisible();
  await expect(page.getByTestId('pieces-hint')).toHaveText('Tocca una zona chiusa dalle linee');
  expect(errors).toEqual([]);
});
