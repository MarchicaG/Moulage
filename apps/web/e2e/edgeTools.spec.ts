import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import type { PatternView } from '../src/generated';
import { boot, dispatch, frames } from './helpers';

/** The tools of an edge: first what makes sense there, the rest behind "More", and one sentence at a time. */

interface Hook {
  state(): { pattern?: PatternView };
}

const golden = (name: string): string => readFileSync(new URL(`../../../tests/golden/${name}/project.json`, import.meta.url), 'utf8');

/** The dress: the side of the skirt takes a slit, a pocket and a flounce, not a zip alone; its waist no flounce. */
const [SIDE, WAIST] = [14, 4];
const SWITCHES = '.edge-tools [role="switch"]:visible';
const SAID = '.edge-say > p:visible';

async function select(page: Page, curve: number): Promise<void> {
  const pattern = () => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern);
  await expect.poll(async () => (await pattern())?.pieces.some((p) => p.edges.some((e) => e.curve === curve)), { timeout: 30_000 }).toBe(true);
  const piece = (await pattern())!.pieces.find((p) => p.edges.some((e) => e.curve === curve))!.id;
  for (const phase of ['down', 'up']) await dispatch(page, { type: 'patternPointer', phase, gesture: 9000 + curve, atMm: [0, 0], target: { type: 'edge', piece, curve } });
  await frames(page, 6);
}

for (const [name, viewport] of [['desktop', { width: 1440, height: 900 }], ['phone', { width: 390, height: 844 }]] as const) {
  test.describe(`on a ${name}`, () => {
    test.use({ viewport, hasTouch: name === 'phone' });
    for (const lang of ['it', 'en'] as const) {
      test(`two tools at first, the others behind one button, one sentence (${lang})`, async ({ page }) => {
        const errors = await boot(page, `e2e=1&ripresa=no&lang=${lang}`);
        await dispatch(page, { type: 'openExample', json: golden('abito') });
        await page.getByTestId('mode-pattern').click();
        await select(page, SIDE);
        const more = page.getByTestId('edge-more');
        await expect(page.locator(SWITCHES)).toHaveCount(2);
        await expect(page.locator(SAID)).toHaveCount(1);
        await expect(more).toHaveText(lang === 'en' ? 'More · 2' : 'Altro · 2');
        await expect(more).toHaveAttribute('aria-expanded', 'false');
        await page.screenshot({ path: `test-results/edge-tools-${name}-${lang}.png` });
        await more.click();
        await expect(page.locator(SWITCHES)).toHaveCount(4);
        await expect(page.locator(SAID)).toHaveCount(1);
        await expect(more).toHaveText(lang === 'en' ? 'Less' : 'Meno');
        if (name === 'phone') for (const b of [...(await page.locator(SWITCHES).all()), more]) expect((await b.boundingBox())!.height).toBeGreaterThanOrEqual(44);
        // What is put on stays in sight when the rest is folded away.
        await page.getByTestId('flounce-switch').click();
        await expect(page.getByTestId('flounce-switch')).toHaveAttribute('aria-checked', 'true');
        await more.click();
        await expect(page.getByTestId('flounce-switch')).toBeVisible();
        // The slit would take the flounce off: said before the tap.
        await expect(page.getByTestId('slit-help')).toBeVisible();
        await expect(page.getByTestId('slit-help')).toContainText(lang === 'en' ? /takes the flounce off the pattern/i : /toglie il volant dal cartamodello/i);
        // Another edge starts folded; a tool that cannot go says why when it is tapped, and does nothing.
        await select(page, WAIST);
        await expect(more).toHaveAttribute('aria-expanded', 'false');
        await more.click();
        const flounce = page.getByTestId('flounce-switch');
        await expect(flounce).toHaveAttribute('aria-disabled', 'true');
        await flounce.click({ force: true });
        await expect(page.getByTestId('flounce-help')).toBeVisible();
        await expect(page.locator(SAID)).toHaveCount(1);
        await expect(flounce).toHaveAttribute('aria-checked', 'false');
        expect(errors).toEqual([]);
      });
    }
  });
}
