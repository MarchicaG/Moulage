import { expect, test, type Page } from '@playwright/test';
import type { DrapeView } from '../src/generated';
import { boot, frames } from './helpers';

/**
 * The garment on screen with the core for real (M4-T09, M4-T17): the dress of the example
 * "Abito", mirrored, worn with "Addosso", falls onto the body and comes to rest: every shader
 * of the solver, the pass of the rest and the normals are compiled and run by the GPU of the
 * browser, the reading of the rest comes back through the browser's map. It is drawn from
 * the buffers of the simulation. Off, it is gone. No WebGPU validation error, as a console
 * error or a warning.
 */

const drape = (page: Page) =>
  page.evaluate(() => ((window as unknown as { __mouE2E: { state(): { drape?: DrapeView } } }).__mouE2E.state().drape?.state.type ?? 'none'));

/**
 * Pixels of calico (the warm, light face of the fabric, D72) left and right of the middle of
 * the canvas. The body is grey, the background near black, the lines thin and cold.
 */
async function calico(page: Page): Promise<[number, number]> {
  const png = await page.getByTestId('viewport-canvas').screenshot();
  return page.evaluate(async (b64) => {
    const img = new Image();
    img.src = `data:image/png;base64,${b64}`;
    await img.decode();
    const c = document.createElement('canvas');
    c.width = img.width;
    c.height = img.height;
    const ctx = c.getContext('2d') as CanvasRenderingContext2D;
    ctx.drawImage(img, 0, 0);
    const d = ctx.getImageData(0, 0, img.width, img.height).data;
    const halves: [number, number] = [0, 0];
    const mid = Math.floor(img.width / 2);
    for (let i = 0; i < d.length; i += 4) {
      const [r, g, b] = [d[i]!, d[i + 1]!, d[i + 2]!];
      const x = (i / 4) % img.width;
      if (x !== mid && r >= 90 && r - b >= 18 && r - g <= 25) halves[x > mid ? 1 : 0]++;
    }
    return halves;
  }, png.toString('base64'));
}

test('the worn dress is drawn on both halves of the body, and off it is gone; no WebGPU error', async ({ page }) => {
  // The fall follows the time at twice its speed (D100): some six seconds simulated in three.
  test.setTimeout(180_000);
  const warnings: string[] = [];
  page.on('console', (m) => {
    if (m.type() === 'warning' && /webgpu|gpuvalidation|validation error|wgsl/i.test(m.text())) warnings.push(m.text());
  });
  const errors = await boot(page, 'e2e=1&esempio=abito');
  await page.getByTestId('mode-body').click();
  await frames(page, 4);
  const [offL, offR] = await calico(page);

  // Animation frames from here on: the core runs one frame in each, two steps of the fall at
  // 60 Hz (D100).
  const rafs = () => page.evaluate(() => (window as unknown as { __rafs: number }).__rafs);
  await page.evaluate(() => {
    const w = window as unknown as { __rafs: number };
    w.__rafs = 0;
    const tick = () => {
      w.__rafs += 1;
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
  await page.getByTestId('worn-switch').click();
  // `preparing` (the field of the skin and the garment, in slices), `falling` (some six
  // seconds simulated, two steps a frame at 60 Hz), `still`.
  const seen: string[] = [];
  const at: number[] = [];
  const start = Date.now();
  while (Date.now() - start < 120_000) {
    const now = await drape(page);
    if (seen[seen.length - 1] !== now) {
      seen.push(now);
      at.push(await rafs());
    }
    if (now === 'still') break;
    await frames(page, 2);
  }
  const falling = at[seen.indexOf('falling')] ?? NaN;
  const still = at[seen.indexOf('still')] ?? NaN;
  console.log(
    `drape: ${seen.join(' → ')} in ${((Date.now() - start) / 1000).toFixed(1)} s, ` +
      `${falling} frames preparing, ${still - falling} falling (about ${((still - falling) / 60).toFixed(2)} s at 60 Hz, twice that simulated)`,
  );
  expect(seen.slice(-2), 'it falls, then it is still').toEqual(['falling', 'still']);
  expect(seen.filter((s) => !['off', 'preparing', 'falling', 'still'].includes(s)), 'no other state').toEqual([]);
  await frames(page, 6);
  const [left, right] = await calico(page);
  console.log(`calico px: off ${offL}+${offR}, on ${left}+${right}`);
  expect(left, 'left half of the dress').toBeGreaterThan(200);
  expect(right, 'right half of the dress').toBeGreaterThan(200);
  expect(Math.abs(left - right), 'the two halves alike').toBeLessThan(Math.max(left, right) / 4);
  expect(offL + offR, 'no calico before').toBeLessThan((left + right) / 10);

  await page.getByTestId('worn-switch').click();
  await expect.poll(() => drape(page)).toBe('off');
  await frames(page, 4);
  const [againL, againR] = await calico(page);
  expect(againL + againR, 'gone when off').toBeLessThan((left + right) / 10);

  expect(errors).toEqual([]);
  expect(warnings).toEqual([]);
});

test('a fabric on the worn dress: the cloth settles again, Annulla brings Tela back (M4-T24)', async ({ page }) => {
  test.setTimeout(240_000);
  const errors = await boot(page, 'e2e=1&esempio=abito');
  await page.getByTestId('mode-body').click();
  await expect(page.getByTestId('fabrics')).toHaveCount(0);
  await page.getByTestId('worn-switch').click();
  await expect.poll(() => drape(page), { timeout: 120_000 }).toBe('still');
  await expect(page.getByTestId('fabric-tela')).toHaveAttribute('aria-pressed', 'true');
  await page.getByTestId('fabric-seta').click();
  await expect(page.getByTestId('fabric-seta')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('fabric-tela')).toHaveAttribute('aria-pressed', 'false');
  await expect.poll(() => drape(page), { timeout: 120_000 }).toBe('still');
  await page.getByTestId('undo').click();
  await expect(page.getByTestId('fabric-tela')).toHaveAttribute('aria-pressed', 'true');
  await expect.poll(() => drape(page), { timeout: 120_000 }).toBe('still');
  expect(errors).toEqual([]);
});
