import { expect, test, type CDPSession, type Page } from '@playwright/test';
import type { DrapeView, HistoryView, InteractionView, PatternView, PiecesView } from '../src/generated';
import { CENTRE_BACK } from '../src/generated';
import { anchors, anchorsOff, bootGolden, dispatch, frames, touch, type Pt, unfold } from './helpers';

/** The slit at the hem put, dragged, taken away and undone beside a zip, then worn (M8, "Tappa spacco"), with the core for real. */

interface Hook {
  state(): { pattern?: PatternView; interaction: InteractionView; pieces?: PiecesView; drape?: DrapeView; history: HistoryView };
}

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

const lengths = (page: Page, of: 'slits' | 'closures'): Promise<number[]> =>
  page.evaluate((of) => ((window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern?.[of] ?? []).map((c) => c.labelCm), of);

const drape = (page: Page) => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().drape?.state.type ?? 'none');

const middle = async (page: Page, testid: string): Promise<Pt> => {
  const b = (await page.getByTestId(testid).first().boundingBox())!;
  return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
};

const onEdge = (page: Page, curve: number, share: number): Promise<Pt> =>
  page.evaluate(
    ([curve, share]) => {
      const el = document.querySelector(`[data-hit="edge"][data-curve="${curve}"]`) as SVGPathElement;
      const p = el.getPointAtLength(el.getTotalLength() * share!).matrixTransform(el.getScreenCTM()!);
      return { x: p.x, y: p.y };
    },
    [curve, share] as const,
  );

async function drag(page: Page, device: Device, from: Pt, dy: number, during?: () => Promise<void>): Promise<void> {
  await device.down(from);
  for (let i = 1; i <= 8; i++) {
    await device.move({ x: from.x, y: from.y + (dy * i) / 8 });
    await frames(page, 1);
  }
  await frames(page, 2);
  await during?.();
  await device.up();
  await frames(page, 4);
}

/** Two boxes of the page do not touch. */
async function apart(page: Page, a: string, b: string): Promise<void> {
  const [p, q] = [(await page.getByTestId(a).first().boundingBox())!, (await page.getByTestId(b).first().boundingBox())!];
  const clear = p.x + p.width <= q.x || q.x + q.width <= p.x || p.y + p.height <= q.y || q.y + q.height <= p.y;
  expect(clear, `${a} is clear of ${b}`).toBe(true);
}

async function wholeGesture(page: Page, device: Device, name: string, phone: boolean): Promise<void> {
  test.setTimeout(150_000);
  const shot = (what: string) => page.screenshot({ path: `test-results/slit-${name}-${what}.png` });
  const errors = await bootGolden(page, 'gonna-piega');
  await page.waitForFunction(
    () => ((window as unknown as { __mouE2E: Hook }).__mouE2E.state().pieces?.pieces ?? []).some((p) => p.status.type === 'ok'),
    null,
    { timeout: 30_000 },
  );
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

  const at = await onEdge(page, CENTRE_BACK, 0.5);
  await device.down(at);
  await device.up();
  const [zip, slit] = [page.getByTestId('zip-switch'), page.getByTestId('slit-switch')];
  await unfold(page, 'slit-switch');
  await expect(slit).toHaveAttribute('aria-checked', 'false');
  await shot('1-offer');
  await slit.click();
  await expect(slit).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByTestId('slit-length')).toHaveText('20 cm');
  await expect(page.getByTestId('slit-help')).toContainText(/trascina la maniglia/i);
  await expect(zip).toHaveAttribute('aria-checked', 'false');
  await zip.click();
  await expect.poll(() => lengths(page, 'closures')).toHaveLength(1);
  await expect.poll(() => lengths(page, 'slits')).toEqual([20]);
  const zips = await lengths(page, 'closures');
  await frames(page, 8);
  await shot('2-both');

  // On a phone the two switches are on one row, on the screen, and off the pieces' handles.
  const [a, b] = [(await zip.boundingBox())!, (await slit.boundingBox())!];
  if (phone) {
    expect(Math.abs(a.y - b.y)).toBeLessThan(2);
    const handle = (await page.locator('[data-hit="slit"] rect').first().boundingBox())!;
    for (const box of [a, b, handle]) expect(box.x >= 0 && box.x + box.width <= 390).toBe(true);
    await expect(page.getByTestId('pattern-ruler')).toHaveCount(0);
  }
  await apart(page, 'zip-switch', 'slit-switch');

  const id = (await page.locator('[data-hit="slit"]').first().getAttribute('data-testid'))!;
  for (const over of ['zip-switch', 'slit-switch']) await apart(page, id, over);
  await drag(page, device, await middle(page, id), -30, async () => {
    await expect(page.getByTestId('drag-readout')).toHaveText(/^\d+ cm$/);
    await shot('3-drag');
  });
  const tall = (await lengths(page, 'slits'))[0]!;
  expect(tall).toBeGreaterThan(20);
  expect(await lengths(page, 'closures')).toEqual(zips);
  await page.getByTestId('undo').click();
  await expect.poll(() => lengths(page, 'slits')).toEqual([20]);
  await page.getByTestId('redo').click();
  await expect.poll(() => lengths(page, 'slits')).toEqual([tall]);

  // Esc gives the drag up and keeps the seam selected.
  await drag(page, device, await middle(page, id), 24, async () => {
    expect(await lengths(page, 'slits')).not.toEqual([tall]);
    await page.keyboard.press('Escape');
    await frames(page, 3);
    expect(await lengths(page, 'slits')).toEqual([tall]);
  });
  expect(await lengths(page, 'slits')).toEqual([tall]);
  await expect(slit).toHaveAttribute('aria-checked', 'true');

  // Up against the zip: it stops, says why, and the two handles can still be told apart and taken.
  await drag(page, device, await middle(page, id), -400, async () => {
    await expect(page.getByTestId('slit-help')).toHaveAttribute('data-tone', 'warn');
    await shot('4-held');
  });
  const most = (await lengths(page, 'slits'))[0]!;
  expect(most).toBeGreaterThan(tall);
  const slider = (await page.locator('[data-hit="zip"]').first().getAttribute('data-testid'))!;
  await drag(page, device, await middle(page, slider), -30);
  expect((await lengths(page, 'closures'))[0]!).toBeLessThan(zips[0]!);
  expect(await lengths(page, 'slits')).toEqual([most]);
  await page.getByTestId('undo').click();
  await expect.poll(() => lengths(page, 'closures')).toEqual(zips);
  await page.getByTestId('undo').click();
  await expect.poll(() => lengths(page, 'slits')).toEqual([tall]);

  // Two taps take it away and leave the zip; one Annulla puts it back.
  const grip = await middle(page, id);
  for (let i = 0; i < 2; i++) {
    await device.down(grip);
    await device.up();
  }
  await expect.poll(() => lengths(page, 'slits')).toEqual([]);
  await expect(slit).toHaveAttribute('aria-checked', 'false');
  expect(await lengths(page, 'closures')).toEqual(zips);
  await page.getByTestId('undo').click();
  await expect.poll(() => lengths(page, 'slits')).toEqual([tall]);

  // The order of sewing says it, before the hem.
  await page.getByTestId('ready-sewing-toggle').click();
  const steps = await page.getByTestId('ready-sewing').innerText();
  expect(steps).toContain(`Spacco di ${tall} cm al centro dietro`);
  expect(steps.indexOf('Spacco di')).toBeLessThan(steps.indexOf('Fai l’orlo'));
  expect(steps).toContain('dal segno dello spacco fino al segno dell’apertura');
  await shot('5-steps');
  await page.getByTestId('ready-sewing-toggle').click();

  // Worn: the garment falls again with the slit in it.
  if (phone) await page.getByRole('tab', { name: 'Corpo' }).click();
  await page.getByTestId('worn-switch').click({ timeout: 10_000 });
  await dispatch(page, { type: 'cameraView', view: 'back' });
  await expect.poll(() => drape(page), { timeout: 120_000 }).toBe('still');
  await page.waitForTimeout(800);
  await shot('6-worn');
  expect(errors).toEqual([]);
}

test.describe('on a desktop', () => {
  test.use({ viewport: { width: 1440, height: 900 } });
  test('a slit beside a zip: put, dragged, taken away, undone, worn', async ({ page }) => wholeGesture(page, mouse(page), 'desktop', false));

  test('no switch where the seam does not rise from a hem', async ({ page }) => {
    const errors = await bootGolden(page, 'abito');
    await page.getByTestId('mode-pattern').click();
    // The side of the bodice (line 3) ends at the waist, the side of the skirt (line 14) at the hem.
    await expect(page.locator('[data-hit="edge"][data-curve="3"]').first()).toBeAttached({ timeout: 30_000 });
    await frames(page, 8);
    const tap = async (curve: number) => {
      const p = await onEdge(page, curve, 0.4);
      await page.mouse.click(p.x, p.y);
      await expect(page.getByTestId('edge-tools')).toBeVisible();
      await unfold(page, 'zip-switch');
    };
    await tap(3);
    await expect(page.getByTestId('slit-switch')).toHaveCount(0);
    await tap(14);
    await unfold(page, 'slit-switch');
    await expect(page.getByTestId('slit-switch')).toBeVisible();
    expect(errors).toEqual([]);
  });
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });
  test('a slit beside a zip: put, dragged, taken away, undone, worn', async ({ page }) =>
    wholeGesture(page, finger(await page.context().newCDPSession(page)), 'phone', true));

  test('in Linee, on the centre tapped', async ({ page }) => {
    const errors = await bootGolden(page, 'gonna-piega');
    await page.getByTestId('mode-lines').click();
    await dispatch(page, { type: 'cameraView', view: 'back' });
    await page.waitForTimeout(600);
    const a = await anchors(page);
    await anchorsOff(page);
    const [waist, crotch] = [a.waistBack!, a.crotch!];
    await page.touchscreen.tap(waist.x, waist.y + (crotch.y - waist.y) * 0.45);
    await expect(page.getByTestId('ctx-centre')).toBeVisible();
    const slit = page.getByTestId('slit-switch');
    await unfold(page, 'slit-switch');
    await expect(slit).toBeEnabled({ timeout: 10_000 });
    await slit.click();
    await expect.poll(() => lengths(page, 'slits')).toEqual([20]);
    // The handle is on the table only: here the sentence says where.
    await expect(page.getByTestId('slit-help')).toContainText('nel Cartamodello');
    await page.getByTestId('zip-switch').click();
    await expect.poll(() => lengths(page, 'closures')).toHaveLength(1);
    await frames(page, 6);
    await page.screenshot({ path: 'test-results/slit-phone-lines.png' });
    await apart(page, 'zip-switch', 'slit-switch');
    await page.getByTestId('undo').click();
    await page.getByTestId('undo').click();
    await expect.poll(() => lengths(page, 'slits')).toEqual([]);
    expect(errors).toEqual([]);
  });
});
