import { expect, test, type Page } from '@playwright/test';

const status = (page: Page) => page.evaluate(() => document.documentElement.dataset.mouStatus);

/** Collects console errors and uncaught page errors. */
function watchErrors(page: Page): string[] {
  const errors: string[] = [];
  page.on('console', (m) => {
    if (m.type() === 'error') errors.push(m.text());
  });
  page.on('pageerror', (e) => errors.push(String(e)));
  return errors;
}

/** Cold-start budget of docs/PLAN.md ("Avvio a freddo web"). */
const COLD_START_MS = 3000;

/** Records `performance.now()` (ms since navigation start) the moment the status leaves `loading`. */
async function recordStatusTime(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const w = window as unknown as { __mouStatusAt?: number };
    new MutationObserver((_, obs) => {
      if (document.documentElement.dataset.mouStatus && document.documentElement.dataset.mouStatus !== 'loading') {
        w.__mouStatusAt = performance.now();
        obs.disconnect();
      }
    }).observe(document, { attributes: true, subtree: true, attributeFilter: ['data-mou-status'] });
  });
}

async function boot(page: Page, path = '/'): Promise<string[]> {
  const errors = watchErrors(page);
  await recordStatusTime(page);
  await page.goto(path);
  await page.waitForFunction(() => document.documentElement.dataset.mouStatus !== 'loading', null, { timeout: 10_000 });
  // `unsupported` and `error` are failures, never skips.
  expect(await status(page), 'app status').toBe('ready');
  return errors;
}

test('starts ready within 3 s, cross-origin isolated, no console errors', async ({ page }) => {
  const errors = await boot(page);
  const readyAt = await page.evaluate(() => (window as unknown as { __mouStatusAt?: number }).__mouStatusAt);
  expect(readyAt, 'ready time recorded').toBeDefined();
  expect(readyAt!, `cold start ${readyAt!.toFixed(0)} ms`).toBeLessThan(COLD_START_MS);
  expect(await page.evaluate(() => crossOriginIsolated)).toBe(true);
  expect(await page.evaluate(() => isSecureContext)).toBe(true);
  await expect(page.getByTestId('status-line')).toContainText(/rev|revisione/i);
  expect(errors).toEqual([]);
});

test('canvas shows the body on the background', async ({ page }) => {
  await boot(page);
  const png = await page.getByTestId('viewport-canvas').screenshot();
  const px = await page.evaluate(async (b64) => {
    const img = new Image();
    img.src = `data:image/png;base64,${b64}`;
    await img.decode();
    const c = document.createElement('canvas');
    c.width = img.width;
    c.height = img.height;
    const ctx = c.getContext('2d') as CanvasRenderingContext2D;
    ctx.drawImage(img, 0, 0);
    const at = (x: number, y: number) => Array.from(ctx.getImageData(x, y, 1, 1).data);
    return { center: at(img.width >> 1, img.height >> 1), corner: at(3, 3) };
  }, png.toString('base64'));
  // Centre: the lit body, a light neutral grey framed at startup. Corner: the light stage, lighter than the body.
  const [r, g, b] = px.center as [number, number, number];
  expect(Math.min(r, g, b), `centre ${px.center}`).toBeGreaterThan(100);
  expect(Math.max(r, g, b) - Math.min(r, g, b), `centre ${px.center} is grey`).toBeLessThanOrEqual(30);
  const [br, bg, bb] = px.corner as [number, number, number];
  expect(Math.min(br, bg, bb), `corner ${px.corner}`).toBeGreaterThan(210);
  expect(Math.min(br, bg, bb) - Math.max(r, g, b), `centre ${px.center} against corner ${px.corner}`).toBeGreaterThan(25);
});

test('slider edits go through the bus; undo and redo take one click each', async ({ page }) => {
  await boot(page);
  const slider = page.getByTestId('measure-waist-slider');
  const value = page.getByTestId('measure-waist-value');
  await expect(value).toHaveValue('68,0');

  // Drag the thumb from its centre by a good distance: one pointer gesture.
  await slider.scrollIntoViewIfNeeded(); // the ease control above pushes the slider down the panel
  const box = (await slider.boundingBox())!;
  const y = box.y + box.height / 2;
  await page.mouse.move(box.x + box.width / 2, y);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.8, y, { steps: 8 });
  await page.mouse.move(box.x + box.width * 0.9, y, { steps: 8 });
  await page.mouse.up();
  await expect(value).not.toHaveValue('68,0');
  const dragged = await value.inputValue();

  await expect(page.getByTestId('undo')).toBeEnabled();
  await page.getByTestId('undo').click();
  await expect(value).toHaveValue('68,0');
  await expect(page.getByTestId('redo')).toBeEnabled();
  await page.getByTestId('redo').click();
  await expect(value).toHaveValue(dragged);
});

test('keyboard steps are one gesture each: two undos for two arrow presses', async ({ page }) => {
  await boot(page);
  const slider = page.getByTestId('measure-waist-slider');
  const value = page.getByTestId('measure-waist-value');
  await slider.focus();
  await page.keyboard.press('ArrowRight');
  await expect(value).toHaveValue('68,5');
  await page.keyboard.press('ArrowRight');
  await expect(value).toHaveValue('69,0');
  await page.getByTestId('undo').click();
  await expect(value).toHaveValue('68,5');
  await page.getByTestId('undo').click();
  await expect(value).toHaveValue('68,0');
  await expect(page.getByTestId('undo')).toBeDisabled();
});

test('Escape during a drag cancels the gesture', async ({ page }) => {
  await boot(page);
  const slider = page.getByTestId('measure-waist-slider');
  await slider.scrollIntoViewIfNeeded(); // the ease control above pushes the slider down the panel
  const value = page.getByTestId('measure-waist-value');
  const box = (await slider.boundingBox())!;
  const y = box.y + box.height / 2;
  await page.mouse.move(box.x + box.width / 2, y);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.9, y, { steps: 8 });
  await expect(value).not.toHaveValue('68,0');
  await page.keyboard.press('Escape');
  await expect(value).toHaveValue('68,0');
  await page.mouse.move(box.x + box.width * 0.95, y, { steps: 4 }); // the rest of the drag is ignored
  await page.mouse.up();
  await expect(value).toHaveValue('68,0');
  await expect(page.getByTestId('undo')).toBeDisabled();
});

test('losing the GPU device shows the error panel with Reload', async ({ page }) => {
  // Keep a handle on the device the app gets, then destroy it as a browser would on a device loss.
  await page.addInitScript(() => {
    const orig = GPUAdapter.prototype.requestDevice;
    GPUAdapter.prototype.requestDevice = async function (this: GPUAdapter, d?: GPUDeviceDescriptor) {
      const dev = await orig.call(this, d);
      (window as unknown as { __dev: GPUDevice }).__dev = dev;
      return dev;
    };
  });
  await boot(page);
  await page.evaluate(() => (window as unknown as { __dev: GPUDevice }).__dev.destroy());
  const panel = page.getByTestId('gpu-error');
  await expect(panel).toBeVisible();
  await expect(panel).toContainText('Errore della GPU');
  await expect(page.getByTestId('reload')).toHaveText('Ricarica');
  await expect(page.getByTestId('panel')).toHaveCount(0);
  await page.getByTestId('reload').click();
  await page.waitForFunction(() => document.documentElement.dataset.mouStatus === 'ready');
  await expect(page.getByTestId('panel')).toBeVisible();
});

test('perf overlay shows CPU and GPU times (switch visible with ?dev=1)', async ({ page }) => {
  await boot(page, '/?dev=1');
  await expect(page.getByTestId('perf')).toHaveCount(0);
  await page.getByTestId('perf-toggle').check();
  const perf = page.getByTestId('perf');
  await expect(perf).toBeVisible();
  await expect(perf).toContainText(/\d+\.\d+ ms/);
  // GPU pass timings (timestamp queries) appear once a frame has been measured.
  await expect(perf).toContainText(/\d+\.\d{3} ms/);
});

test('perf switch is in the DOM but hidden without ?dev=1; the P key toggles the overlay', async ({ page }) => {
  await boot(page);
  await expect(page.getByTestId('perf-toggle')).toHaveCount(1);
  await expect(page.getByTestId('perf-toggle')).toBeHidden();
  await page.keyboard.press('p');
  await expect(page.getByTestId('perf')).toBeVisible();
  await page.keyboard.press('p');
  await expect(page.getByTestId('perf')).toHaveCount(0);
});

test('without WebGPU the app reports unsupported and explains why', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined, configurable: true });
    // `'gpu' in navigator` must be false too.
    delete (Navigator.prototype as unknown as Record<string, unknown>).gpu;
  });
  await page.goto('/');
  await page.waitForFunction(() => document.documentElement.dataset.mouStatus === 'unsupported', null, { timeout: 3000 });
  await expect(page.getByTestId('problem')).toContainText('WebGPU');
});
