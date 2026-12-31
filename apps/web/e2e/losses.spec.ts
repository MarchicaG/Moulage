import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import type { InteractionView, PatternView } from '../src/generated';
import { boot, dispatch, frames, unfold } from './helpers';

/**
 * Nothing the user made goes without a word: a zip in the seam of a flounce says before the tap that the flounce
 * goes, the table says that it is gone and why, and one undo brings it back.
 */

interface Hook {
  state(): { pattern?: PatternView; interaction: InteractionView };
}
const problem = (page: Page) => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern?.flounces?.[0]?.problem);
const golden = (name: string): string => readFileSync(new URL(`../../../tests/golden/${name}/project.json`, import.meta.url), 'utf8');
/** A side seam of the dress. */
const SEAM = 3;
/** Its neckline and its hem. */
const NECK = 0;
const HEM = 11;
/** The centre back. */
const BACK = 4294967294;

for (const { name, viewport } of [
  { name: 'desktop', viewport: { width: 1440, height: 900 } },
  { name: 'phone', viewport: { width: 390, height: 844 } },
]) {
  test(`a zip in the seam of a flounce (${name})`, async ({ page }) => {
    test.setTimeout(120_000);
    await page.setViewportSize(viewport);
    const errors = await boot(page, 'e2e=1&ripresa=no&lang=en');
    await dispatch(page, { type: 'openExample', json: golden('abito') });
    await page.getByTestId('mode-pattern').click();
    await page.waitForFunction(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern?.pieces.some((p) => p.edges.some((e) => e.curve === 3 && e.kind === 'seam')), null, { timeout: 30_000 });
    await dispatch(page, { type: 'setFlounce', curve: SEAM, flounce: { depthMm: 80, fullness: 2 }, gesture: 9001 });
    await dispatch(page, { type: 'endGesture', gesture: 9001 });
    await expect.poll(() => problem(page)).toBeNull();
    const piece = await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern!.pieces.find((p) => p.edges.some((e) => e.curve === 3))!.id);
    for (const phase of ['down', 'up']) await dispatch(page, { type: 'patternPointer', phase, gesture: 9002, atMm: [0, 0], target: { type: 'edge', piece, curve: SEAM } });

    // Behind "More", with the warning as soon as it is in sight: before any tap on it.
    await unfold(page, 'zip-switch');
    const help = page.locator('[data-testid="zip-help"], [data-testid="slit-help"]').first();
    // The dress opens at the back by itself, and a zip chosen elsewhere would close it: refused, with what to do first.
    await expect(help).toContainText('The garment opens at the centre back. A zip here would take the place of that opening, and you could not get in. Put a zip there first, then this one.');
    await dispatch(page, { type: 'setZip', curve: BACK, on: true, gesture: 9003 });
    await expect(help).toContainText('takes the flounce off the pattern. “Undo” puts everything back.');
    await expect(help).toBeInViewport();
    await expect(page.getByTestId('ready-off')).toHaveCount(0);
    await frames(page, 8);
    await page.screenshot({ path: `test-results/losses-${name}-before.png` });

    await page.getByTestId('zip-switch').click();
    await expect.poll(() => problem(page)).toBe('opening');
    await expect(page.getByTestId('ready-off')).toHaveText(/^The flounce is not on the pattern now\. A flounce does not fit in a seam that opens/);
    await frames(page, 8);
    await page.screenshot({ path: `test-results/losses-${name}-after.png` });

    await page.getByTestId('undo').click();
    await expect.poll(() => problem(page)).toBeNull();
    await expect(page.getByTestId('ready-off')).toHaveCount(0);
    expect(errors).toEqual([]);
  });
}

test('a zip down the centre back: its chips say that it goes', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const errors = await boot(page, 'e2e=1&ripresa=no&lang=en');
  await dispatch(page, { type: 'openExample', json: golden('gonna-guidata') });
  await page.getByTestId('mode-pattern').click();
  const zip = () => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern?.closures?.[0]?.problem);
  await expect.poll(() => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern?.pieces.length)).toBe(2);
  await dispatch(page, { type: 'setZip', curve: BACK, on: true, gesture: 9001 });
  await expect.poll(zip).toBeNull();
  for (const phase of ['down', 'up']) await dispatch(page, { type: 'patternPointer', phase, gesture: 9002, atMm: [0, 0], target: { type: 'edge', piece: 1, curve: BACK } });
  const help = page.getByTestId('centre-help');
  await expect(help).toHaveText('Fold, open or buttons: takes the zip off the pattern. “Undo” puts everything back.');
  await expect(help).toBeInViewport();
  await frames(page, 8);
  await page.screenshot({ path: 'test-results/losses-centre.png' });
  await page.getByTestId('centre-fold').click();
  await expect.poll(zip).not.toBeNull();
  await page.getByTestId('undo').click();
  await expect.poll(zip).toBeNull();
  expect(errors).toEqual([]);
});

for (const { name, viewport } of [
  { name: 'desktop', viewport: { width: 1440, height: 900 } },
  { name: 'phone', viewport: { width: 390, height: 844 } },
]) {
  test(`a collar whose buttons go down through a flounce (${name})`, async ({ page }) => {
    test.setTimeout(120_000);
    await page.setViewportSize(viewport);
    const errors = await boot(page, 'e2e=1&ripresa=no&lang=en');
    await dispatch(page, { type: 'openExample', json: golden('abito') });
    await page.getByTestId('mode-pattern').click();
    const pattern = () => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern);
    await expect.poll(async () => (await pattern())?.collarable, { timeout: 30_000 }).toContain(NECK);
    await dispatch(page, { type: 'setFlounce', curve: HEM, flounce: { depthMm: 80, fullness: 2 }, gesture: 9001 });
    await dispatch(page, { type: 'endGesture', gesture: 9001 });
    await expect.poll(() => problem(page)).toBeNull();
    const piece = (await pattern())!.pieces.find((p) => p.edges.some((e) => e.curve === NECK))!.id;
    for (const phase of ['down', 'up']) await dispatch(page, { type: 'patternPointer', phase, gesture: 9002, atMm: [0, 0], target: { type: 'edge', piece, curve: NECK } });

    const help = page.getByTestId('collar-help');
    await expect(help).toContainText('Collar: takes the flounce off the pattern. “Undo” puts everything back.');
    await expect(help).toHaveAttribute('data-tone', 'warn');
    await expect(help).toBeInViewport();
    await frames(page, 8);
    await page.screenshot({ path: `test-results/losses-collar-${name}-before.png` });

    await page.getByTestId('finish-collar').click();
    await expect.poll(async () => (await pattern())?.collars?.map((c) => c.problem)).toEqual([null]);
    await expect.poll(() => problem(page)).not.toBeNull();
    await expect(page.getByTestId('ready-off')).toHaveText(/^The flounce is not on the pattern now\. /);
    // The other finish of the neckline takes the collar's place: told, not an alarm.
    await expect(help).toContainText('Bias or facing: takes the collar off the pattern.');
    await frames(page, 8);
    await page.screenshot({ path: `test-results/losses-collar-${name}-after.png` });

    await page.getByTestId('undo').click();
    await expect.poll(() => problem(page)).toBeNull();
    await expect(page.getByTestId('ready-off')).toHaveCount(0);
    expect((await pattern())?.collars ?? []).toEqual([]);
    expect(errors).toEqual([]);
  });
}
