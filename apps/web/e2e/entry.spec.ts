import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { expect, test, type Page } from '@playwright/test';
import type { InteractionView, PatternView } from '../src/generated';
import { CENTRE_BACK } from '../src/generated';
import { boot, dispatch, frames } from './helpers';

/** "Ci si entra?" (M8-T07): the guided skirt with its back on the fold is a "no"; one tap puts the zip and it is a "yes". */

interface Hook {
  state(): { pattern?: PatternView; interaction: InteractionView };
}

const golden = (name: string): string => readFileSync(fileURLToPath(new URL(`../../../tests/golden/${name}/project.json`, import.meta.url)), 'utf8');

const pattern = (page: Page): Promise<PatternView | undefined> => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern);

async function foldedSkirt(page: Page): Promise<string[]> {
  const errors = await boot(page, 'e2e=1');
  await dispatch(page, { type: 'loadDocument', json: golden('gonna-guidata') });
  await page.getByTestId('mode-pattern').click();
  await expect.poll(async () => (await pattern(page))?.pieces.length ?? 0, { timeout: 30_000 }).toBe(2);
  for (const p of (await pattern(page))!.pieces) {
    await dispatch(page, { type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece: p.id, curve: CENTRE_BACK }, kind: 'fold' }, gesture: null });
  }
  await frames(page, 8);
  return errors;
}

/** Nothing of the line is cut off or over something else. */
async function fits(page: Page): Promise<void> {
  const boxes = await page.evaluate(() => {
    const row = document.querySelector('.ready-row')!;
    const of = (el: Element) => {
      const r = el.getBoundingClientRect();
      return { l: r.left, t: r.top, r: r.right, b: r.bottom };
    };
    return { all: [...row.children].map(of), row: of(row), width: window.innerWidth };
  });
  for (const [i, a] of boxes.all.entries()) {
    expect(a.l).toBeGreaterThanOrEqual(0);
    expect(a.r).toBeLessThanOrEqual(boxes.width);
    for (const b of boxes.all.slice(i + 1)) {
      const apart = a.r <= b.l + 1 || b.r <= a.l + 1 || a.b <= b.t + 1 || b.b <= a.t + 1;
      expect(apart, `${JSON.stringify(a)} over ${JSON.stringify(b)}`).toBe(true);
    }
  }
}

async function oneTap(page: Page, name: string): Promise<void> {
  const errors = await foldedSkirt(page);
  const text = page.getByTestId('ready-entry-text');
  const line = page.getByTestId('ready-line');
  await expect(line).toHaveText('Non ci si entra ancora: non passa dai fianchi');
  await expect(text).toHaveText(/^La vita è \d+ cm, ne servono \d+\.$/);
  // Said first, but not a block.
  await expect(page.getByTestId('print-open')).toBeEnabled();
  await expect(page.locator('.pt-tight')).not.toHaveCount(0);
  await fits(page);
  await page.screenshot({ path: `test-results/entry-${name}-1-no.png` });
  await page.getByTestId('ready-zip').click();
  await expect(text).toHaveText(/^Si infila /);
  await expect(line).toHaveText('Pronto per la stampa');
  await expect(page.getByTestId('ready-zip')).toHaveCount(0);
  await expect(page.locator('.pt-tight')).toHaveCount(0);
  await frames(page, 6);
  await fits(page);
  await page.screenshot({ path: `test-results/entry-${name}-2-yes.png` });

  // The slider up towards the waist: the verdict changes under the finger, before the release.
  const slider = (await page.locator('[data-hit="zip"]').first().boundingBox())!;
  const at = { x: slider.x + slider.width / 2, y: slider.y + slider.height / 2 };
  const waist = (await page.locator('[data-hit="zip"]').first().getAttribute('data-piece-id'))!;
  const top = (await page.getByTestId(`table-piece-${waist}`).boundingBox())!.y;
  await page.mouse.move(at.x, at.y);
  await page.mouse.down();
  await page.mouse.move(at.x, (at.y + top) / 2, { steps: 6 });
  await page.mouse.move(at.x, top + 12, { steps: 6 });
  await expect(line).toHaveText(/^Non ci si entra ancora/);
  await expect(page.getByTestId('ready-zip')).toHaveText('Allunga la cerniera');
  await page.screenshot({ path: `test-results/entry-${name}-3-drag.png` });
  await page.mouse.up();
  await frames(page, 4);
  await page.getByTestId('undo').click();
  await expect(text).toHaveText(/^Si infila /);
  await page.getByTestId('undo').click();
  await expect(line).toHaveText(/^Non ci si entra ancora/);
  expect((await pattern(page))?.closures ?? []).toEqual([]);
  expect(errors).toEqual([]);
}

test.describe('on a desktop', () => {
  test.use({ viewport: { width: 1440, height: 900 } });
  test('one tap lets the wearer in', async ({ page }) => oneTap(page, 'desktop'));

  test('half a garment: nothing is said', async ({ page }) => {
    await boot(page, 'e2e=1');
    await dispatch(page, { type: 'loadDocument', json: golden('gonna') });
    await page.getByTestId('mode-pattern').click();
    await expect(page.getByTestId('ready-line')).toHaveText('Pronto per la stampa', { timeout: 30_000 });
    await expect(page.getByTestId('ready-entry')).toHaveCount(0);
  });
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });
  test('one tap lets the wearer in', async ({ page }) => oneTap(page, 'phone'));
});
