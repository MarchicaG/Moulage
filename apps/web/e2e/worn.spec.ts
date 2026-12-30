import { expect, test } from '@playwright/test';
import type { DrapeView } from '../src/generated';
import { boot, frames, state } from './helpers';

/**
 * "Addosso" with the core for real (M4-T11).
 *
 * The core builds the garment (M4-T03): `preparing`, then `falling`, then `still` (M4-T17);
 * "Rimetti addosso" shows from `falling` on. The `unavailable` branch is kept for a core that
 * cannot wear the example (`noPieces`, `notSewn`, `notPlaced`).
 */
const WHAT_ON_DOES = 'worn' as 'unavailable' | 'worn';
const NOT_BUILT = 'Non c’è ancora un capo da mettere addosso: traccia le linee in Linee, poi tocca una zona in Pezzi, o apri un esempio.';

const drape = (page: import('@playwright/test').Page) =>
  page.evaluate(() => ((window as unknown as { __mouE2E: { state(): { drape?: DrapeView } } }).__mouE2E.state().drape?.state.type ?? 'none'));

test('Addosso on: the sentence and the switch off again; off stays off; no errors', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&esempio=corpetto');
  const sw = page.getByTestId('worn-switch');
  await expect(sw).toHaveAttribute('aria-checked', 'false');
  await sw.click();
  if (WHAT_ON_DOES === 'unavailable') {
    await expect(page.getByTestId('worn-note')).toHaveText(NOT_BUILT);
    await expect(sw).toHaveAttribute('aria-checked', 'false');
    expect(await drape(page)).toBe('unavailable');
  } else {
    await expect(sw).toHaveAttribute('aria-checked', 'true');
    await expect(page.getByTestId('worn-state')).toBeVisible();
    await expect(page.getByTestId('worn-redrape')).toBeVisible({ timeout: 20_000 });
    await sw.click();
    await expect(sw).toHaveAttribute('aria-checked', 'false');
    expect(await drape(page)).toBe('off');
  }
  await frames(page, 4);
  // The rest of the app goes on.
  await page.getByTestId('mode-pieces').click();
  await expect(page.getByTestId('worn-switch')).toBeVisible();
  await page.getByTestId('mode-pattern').click();
  await expect(page.getByTestId('worn-switch')).toBeVisible();
  await page.getByTestId('mode-lines').click();
  await expect(page.getByTestId('worn-switch')).toHaveCount(0);
  expect(errors).toEqual([]);
});

/** A device that is short of what the simulation needs: the page reads one storage buffer limit lower (the core reads `device.limits`). */
async function deviceShortOfStorage(page: import('@playwright/test').Page): Promise<void> {
  await page.addInitScript(() => {
    const real = Object.getOwnPropertyDescriptor(GPUDevice.prototype, 'limits')!;
    Object.defineProperty(GPUDevice.prototype, 'limits', {
      configurable: true,
      get() {
        const limits = real.get!.call(this) as GPUSupportedLimits;
        return new Proxy(limits, { get: (t, k) => (k === 'maxStorageBuffersPerShaderStage' ? 2 : Reflect.get(t, k) as unknown) });
      },
    });
  });
}

test('a device that cannot run the cloth: one sentence, the switch turns off, the rest of the app works (M4-T30)', async ({ page }) => {
  await deviceShortOfStorage(page);
  const errors = await boot(page, 'e2e=1&esempio=abito');
  const sw = page.getByTestId('worn-switch');
  await sw.click();
  await expect(page.getByTestId('worn-note')).toHaveText('Questo dispositivo non regge il capo addosso: tutto il resto funziona.');
  expect(await drape(page)).toBe('unavailable');
  await expect(page.getByTestId('fabrics')).toHaveCount(0);
  await expect(page.getByTestId('worn-redrape')).toHaveCount(0);
  // The switch turns it off again; the body, the pattern and the lines work without the garment.
  await sw.click();
  await expect(sw).toHaveAttribute('aria-checked', 'false');
  await expect(page.getByTestId('worn-note')).toHaveCount(0);
  await page.getByTestId('mode-pattern').click();
  await frames(page, 4);
  await page.getByTestId('mode-body').click();
  await page.getByTestId('size-50').click();
  await expect(page.getByTestId('size-50')).toHaveAttribute('aria-pressed', 'true');
  await page.getByTestId('undo').click();
  expect(errors).toEqual([]);
});

test('opening an example turns "Addosso" on; turned off, the next examples leave it off', async ({ page }) => {
  test.setTimeout(180_000);
  const errors = await boot(page, 'e2e=1&ripresa=no&esempio=abito&addosso=si');
  const sw = page.getByTestId('worn-switch');
  await expect(sw).toHaveAttribute('aria-checked', 'true');
  await expect.poll(() => drape(page), { timeout: 120_000 }).toBe('still');
  await sw.click();
  await expect.poll(() => drape(page)).toBe('off');
  await page.getByTestId('examples').click();
  await page.getByTestId('examples-gonna').click();
  await expect.poll(async () => (await state(page)).lines.curves.length, { timeout: 10_000 }).toBe(4);
  await frames(page, 6);
  expect(await drape(page)).toBe('off');
  await expect(sw).toHaveAttribute('aria-checked', 'false');
  expect(errors).toEqual([]);
});

test('an example from the start hint falls onto the body, and one undo takes it away', async ({ page }) => {
  test.setTimeout(180_000);
  const errors = await boot(page);
  await page.getByTestId('guide-examples').click();
  await page.getByTestId('example-gonna').click();
  await expect.poll(() => drape(page), { timeout: 120_000 }).toBe('still');
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await state(page)).lines.curves.length).toBe(0);
  expect(errors).toEqual([]);
});

test('on a device that cannot run the cloth an example opens with "Addosso" off and nothing said', async ({ page }) => {
  await deviceShortOfStorage(page);
  const errors = await boot(page, 'e2e=1&ripresa=no&esempio=abito&addosso=si');
  await expect.poll(async () => (await state(page)).lines.curves.length, { timeout: 10_000 }).toBe(11);
  await frames(page, 10);
  await expect(page.getByTestId('worn-switch')).toHaveAttribute('aria-checked', 'false');
  await expect(page.getByTestId('worn-note')).toHaveCount(0);
  await expect(page.getByTestId('toast')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('the words beside the switch follow the garment, and "Rimetti addosso" drops it again (M4-T30)', async ({ page }) => {
  test.setTimeout(240_000);
  const errors = await boot(page, 'e2e=1&esempio=corpetto');
  await page.getByTestId('worn-switch').click();
  const words = new Set<string>();
  const start = Date.now();
  while (Date.now() - start < 120_000) {
    const text = (await page.getByTestId('worn-state').textContent()) ?? '';
    words.add(text);
    if (text === 'fermo') break;
    await frames(page, 2);
  }
  expect([...words].filter((w) => w !== 'fermo').every((w) => ['si prepara', 'cade'].includes(w))).toBe(true);
  await expect(page.getByTestId('worn-state')).toHaveText('fermo');
  await expect(page.getByTestId('worn-redrape')).toBeVisible();

  await page.getByTestId('worn-redrape').click();
  await expect.poll(() => drape(page), { timeout: 20_000 }).not.toBe('still');
  await expect.poll(() => drape(page), { timeout: 120_000 }).toBe('still');
  await expect(page.getByTestId('worn-state')).toHaveText('fermo');
  // Off and on again: it comes back worn, and no error on the way.
  await page.getByTestId('worn-switch').click();
  await expect.poll(() => drape(page)).toBe('off');
  await page.getByTestId('worn-switch').click();
  await expect.poll(() => drape(page), { timeout: 120_000 }).toBe('still');
  expect(errors).toEqual([]);
});
