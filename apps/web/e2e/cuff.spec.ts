import { expect, test, type Page } from '@playwright/test';
import type { InteractionView, PatternView } from '../src/generated';
import { bootGolden, frames, type Pt, unfold } from './helpers';

/**
 * The cuff of a sleeve (M10, `docs/plans/M10-colletto.md`): first on the sample blouse without the core, then with the
 * core for real.
 */

interface Hook {
  state(): { pattern?: PatternView; interaction: InteractionView };
  client: { select(s: object): void; dispatched: { type: string; gesture?: number }[] };
}

const core = (page: Page) => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state());
const heights = async (page: Page): Promise<number[]> => ((await core(page)).pattern?.cuffs ?? []).map((c) => c.heightMm);
const box = async (page: Page, id: string) => (await page.getByTestId(id).boundingBox())!;

/** The slider dragged from 6 cm to 8 cm, in steps. */
async function dragToEight(page: Page): Promise<void> {
  const b = await box(page, 'cuff-slider');
  const x = (mm: number) => b.x + 8 + ((b.width - 16) * (mm - 30)) / 70;
  await page.mouse.move(x(60), b.y + b.height / 2);
  await page.mouse.down();
  for (let mm = 62; mm <= 80; mm += 2) {
    await page.mouse.move(x(mm), b.y + b.height / 2);
    await frames(page, 1);
  }
  await page.mouse.up();
  await frames(page, 4);
}

for (const [name, viewport] of [['desktop', { width: 1440, height: 900 }], ['phone', { width: 390, height: 844 }], ['narrow phone', { width: 320, height: 640 }]] as const) {
  test.describe(`on a ${name}, without the core`, () => {
    test.use({ viewport, hasTouch: name !== 'desktop' });
    for (const lang of ['it', 'en'] as const) {
      test(`the switch does not move, the height is dragged in one gesture (${lang})`, async ({ page }) => {
        await page.goto(`/?tavolo=finto&camicia=1&polsino=aperto&lang=${lang}`);
        await page.waitForFunction(() => document.documentElement.dataset.mouStatus === 'ready');
        await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.client.select({ type: 'edge', piece: 2, curve: 6 }));
        const chip = page.getByTestId('cuff-switch');
        await expect(chip).toHaveAttribute('aria-checked', 'false');
        const before = await box(page, 'cuff-switch');
        await chip.click();
        await expect(page.getByTestId('cuff-height')).toHaveText('6 cm');
        await expect(page.getByTestId('cuff-help')).toHaveText(
          lang === 'en' ? 'Opens 8 cm on seam D, 1 button on each sleeve. The sleeve still ends where you drew it.' : 'Si apre di 8 cm sulla cucitura D, 1 bottone per manica. La manica finisce dove l\'hai disegnata.',
        );
        const after = await box(page, 'cuff-switch');
        expect([after.x, after.y]).toEqual([before.x, before.y]);
        for (const id of ['cuff-switch', 'cuff-slider']) {
          const b = await box(page, id);
          expect(b.x + b.width).toBeLessThanOrEqual(viewport.width);
          if (name !== 'desktop') expect(b.height).toBeGreaterThanOrEqual(44);
        }
        await dragToEight(page);
        await expect(page.getByTestId('cuff-height')).toHaveText('8 cm');
        expect(await heights(page)).toEqual([80]);
        const gestures = await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.client.dispatched.flatMap((c) => (c.type === 'setCuff' ? [c.gesture] : [])));
        expect(new Set(gestures).size).toBe(2);
        await chip.click();
        expect(await heights(page)).toEqual([]);
      });
    }
  });
}

test('without room for one the switch does nothing, and says why', async ({ page }) => {
  await page.goto('/?tavolo=finto&camicia=1&polsino=corto&lang=it');
  await page.waitForFunction(() => document.documentElement.dataset.mouStatus === 'ready');
  await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.client.select({ type: 'edge', piece: 2, curve: 6 }));
  await unfold(page, 'cuff-switch');
  await page.getByTestId('cuff-switch').focus();
  await expect(page.getByTestId('cuff-switch')).toBeDisabled();
  await expect(page.getByTestId('cuff-help')).toHaveText('Qui non c’è posto per un polsino: tra il fondo della manica e la linea sopra servono almeno 6 cm.');
});

test.describe('with the core', () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  /** The garment on the table, with the end of its sleeve selected. */
  async function sleeveOf(page: Page, golden: string): Promise<string[]> {
    const errors = await bootGolden(page, golden);
    await page.getByTestId('mode-pattern').click();
    await expect.poll(async () => (await core(page)).pattern?.cuffable?.length ?? 0, { timeout: 30_000 }).toBeGreaterThan(0);
    await frames(page, 8);
    const curve = (await core(page)).pattern!.cuffable![0]!;
    const p: Pt = await page.evaluate((curve) => {
      const el = document.querySelector(`[data-hit="edge"][data-curve="${curve}"][data-testid^="edge-"]`) as SVGPathElement;
      const p = el.getPointAtLength(el.getTotalLength() * 0.5).matrixTransform(el.getScreenCTM()!);
      return { x: p.x, y: p.y };
    }, curve);
    await page.mouse.click(p.x, p.y);
    return errors;
  }

  test('put, dragged, taken away, each one step of Annulla', async ({ page }) => {
    const errors = await sleeveOf(page, 'camicetta');
    const chip = page.getByTestId('cuff-switch');
    // The sleeve is short: there is room for a cuff, but not for one of 8 cm.
    await expect.poll(async () => (await core(page)).interaction.cuff?.mostMm ?? 0).toBeGreaterThan(0);
    const most = (await core(page)).interaction.cuff!.mostMm!;
    expect(most).toBeGreaterThanOrEqual(30);
    expect(most).toBeLessThan(80);
    await chip.click();
    await expect.poll(() => heights(page)).toEqual([most]);
    await expect(page.locator('[data-testid^="table-extra-cuff-"]')).toHaveCount(1);
    // The hand passes in the sleeve of this garment at every size.
    await expect(page.getByTestId('cuff-help')).toHaveText("Chiuso: la mano passa. La manica finisce dove l'hai disegnata. Più alto non ci sta: sopra, la manica è troppo corta.");
    // The slider stops where the sleeve ends, and says so.
    await dragToEight(page);
    expect(await heights(page)).toEqual([most]);
    await expect(page.getByTestId('cuff-height')).toHaveText(`${most / 10}`.replace('.', ',') + ' cm');
    await chip.click();
    await expect.poll(() => heights(page)).toEqual([]);
    await page.getByTestId('undo').click();
    await expect.poll(() => heights(page)).toEqual([most]);
    await page.getByTestId('undo').click();
    await expect.poll(() => heights(page)).toEqual([]);
    expect(errors).toEqual([]);
  });

  test('a long sleeve ends where it was drawn, with any cuff', async ({ page }) => {
    const errors = await sleeveOf(page, 'corpetto-manica-lunga');
    /** The height of the pieces of the sleeve on the table, mm: the cuff takes its own from them. */
    const sleeve = async () => {
      const { pattern } = await core(page);
      const end = pattern!.cuffable![0]!;
      return pattern!.pieces.filter((p) => p.edges.some((e) => e.curve === end)).map((p) => Math.max(...p.edges.map((e) => e.lenMm)));
    };
    const chip = page.getByTestId('cuff-switch');
    await expect(page.getByTestId('cuff-help')).toContainText("La manica finisce dove l'hai disegnata.");
    const drawn = await sleeve();
    const near = async (mm: number) => (await sleeve()).every((now, i) => Math.abs(now + mm - drawn[i]!) < 1.5);
    await chip.click();
    await expect.poll(() => heights(page)).toEqual([60]);
    await expect.poll(() => near(60)).toBe(true);
    await expect(page.getByTestId('cuff-help')).toHaveText("Chiuso: la mano passa. La manica finisce dove l'hai disegnata.");
    await dragToEight(page);
    await expect.poll(() => heights(page)).toEqual([80]);
    await expect.poll(() => near(80)).toBe(true);
    await page.getByTestId('undo').click();
    await expect.poll(() => near(60)).toBe(true);
    await chip.click();
    await expect.poll(() => heights(page)).toEqual([]);
    await expect.poll(sleeve).toEqual(drawn);
    expect(errors).toEqual([]);
  });
});
