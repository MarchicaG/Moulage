import { expect, test, type Page } from '@playwright/test';
import type { UiUpdate } from '../src/generated';
import { anchors, boot, frames, touch, type Pt } from './helpers';

/**
 * The guided skirt on a phone upright, with a finger, up to the print: every tap on the body is on what the strip
 * names, the body framed as the program frames it (D198), and between the nodes just traced (D197). One tap each: a
 * place that has to be looked for is a place a person does not find.
 */
test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

interface Hook {
  state(): UiUpdate;
}

const state = (page: Page): Promise<UiUpdate> => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state());

async function press(page: Page, testid: string): Promise<void> {
  await page.getByTestId(testid).tap();
  await frames(page, 3);
}

/** A finger on the glass for a few frames, as a person taps. */
async function tapBody(page: Page, at: Pt): Promise<void> {
  const cdp = await page.context().newCDPSession(page);
  await touch(cdp, 'touchStart', [{ id: 1, ...at }]);
  await frames(page, 3);
  await touch(cdp, 'touchEnd', []);
  await frames(page, 3);
}

async function trace(page: Page, at: Pt, chip: RegExp): Promise<void> {
  await tapBody(page, at);
  await expect(page.getByTestId('trace-chip')).toHaveText(chip);
  await press(page, 'trace-chip');
}

const strip = (page: Page) => page.getByTestId('guide-text');

for (const size of [38, 44, 54]) {
  test(`the guided skirt at size ${size}, with a finger`, async ({ page }) => {
    const errors = await boot(page, 'e2e=1');
    await press(page, 'guide-start');
    await press(page, `size-${size}`);
    await expect.poll(async () => (await state(page)).avatar?.size ?? null).toBe(size);
    await press(page, 'mode-lines');
    await expect(strip(page)).toHaveText(/^2 di 11 · Tocca la vita/);

    const at = await anchors(page);
    const [front, side, crotch] = [at.waistFront!, at.waistSideL!, at.crotch!];
    const hips = front.y + (crotch.y - front.y) * 0.72;
    const x = front.x + (side.x - front.x) * 0.6;
    await trace(page, { x, y: front.y }, /^Ricalca la vita$/);
    await expect(strip(page)).toHaveText(/^3 di 11 · Tocca la linea dei fianchi/);
    await trace(page, { x, y: hips }, /^Ricalca .*fianchi/);
    await expect(strip(page)).toHaveText(/^4 di 11 · Scegli Sinistra/);
    await press(page, 'more');
    await press(page, 'view-left');
    await frames(page, 6);
    // Seen from the left the line runs down the thigh, below the crotch.
    const left = await anchors(page);
    await trace(page, { x: left.crotch!.x, y: left.crotch!.y + (left.crotch!.y - left.waistSideL!.y) * 0.4 }, /^Ricalca .*fianco/);
    await expect(strip(page)).toHaveText(/^5 di 11 · Tocca Pezzi/);

    await press(page, 'mode-pieces');
    await press(page, 'more');
    await press(page, 'view-front');
    await frames(page, 6);
    // The panel of the pieces takes the bottom of the screen: the body is framed again in what is left.
    const now = await anchors(page);
    await tapBody(page, { x: (now.waistFront!.x + now.waistSideL!.x) / 2, y: now.waistFront!.y + (now.crotch!.y - now.waistFront!.y) * 0.36 });
    await expect.poll(async () => (await state(page)).guide?.pieces).toBe(1);
    await press(page, 'more');
    await press(page, 'view-back');
    await frames(page, 6);
    const back = await anchors(page);
    const [centre, right] = [back.waistBack!, back.waistSideR!];
    await tapBody(page, { x: (centre.x + right.x) / 2, y: centre.y + (back.crotch!.y - centre.y) * 0.36 });
    await expect.poll(async () => (await state(page)).guide?.pieces).toBe(2);
    await expect(strip(page)).toHaveText(/^7 di 11 · Tocca Cartamodello/);

    // On the table: the hem, the centre back with its zip, the waistband.
    await press(page, 'mode-pattern');
    await expect(strip(page)).toHaveText(/^7 di 11 · Sul cartamodello/);
    const middle = async (testid: string): Promise<Pt> => {
      // The table is laid out again after each step: the place where the edge comes to rest.
      let b = (await page.getByTestId(testid).boundingBox())!;
      for (let same = 0; same < 5; ) {
        await frames(page, 4);
        const now = (await page.getByTestId(testid).boundingBox())!;
        same = Math.abs(now.x - b.x) + Math.abs(now.y - b.y) < 0.5 ? same + 1 : 0;
        b = now;
      }
      return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
    };
    const [first, second] = (await state(page)).pieces!.pieces.map((p) => p.id);
    const edges = async (id: number) => (await state(page)).pattern!.pieces.find((p) => p.id === id)!.edges;
    await expect(page.getByTestId(`hem-handle-${first}`)).toBeVisible({ timeout: 30_000 });
    const hem = await middle(`hem-handle-${first}`);
    const cdp = await page.context().newCDPSession(page);
    await touch(cdp, 'touchStart', [{ id: 1, ...hem }]);
    for (let k = 1; k <= 10; k++) {
      await touch(cdp, 'touchMove', [{ id: 1, x: hem.x, y: hem.y + 9 * k }]);
      await frames(page, 1);
    }
    await touch(cdp, 'touchEnd', []);
    await expect(strip(page)).toHaveText(/^8 di 11 · Sul Pezzo 2/);
    await tapBody(page, await middle(`edge-${second}-${(await edges(second!)).findIndex((e) => e.kind === 'fold')}`));
    await press(page, 'centre-seam');
    await expect(strip(page)).toHaveText(/^9 di 11 · .*Cerniera/);
    await press(page, 'zip-switch');
    await expect(strip(page)).toHaveText(/^10 di 11 · .*Cinturino/);
    await tapBody(page, await middle(`edge-${first}-${(await edges(first!)).findIndex((e) => e.kind === 'free' && !e.hem)}`));
    await press(page, 'band-switch');
    await expect(strip(page)).toHaveText(/^11 di 11 · Tocca Stampa/);
    await expect(page.getByTestId('print-open')).toBeInViewport();
    expect(errors).toEqual([]);
  });
}
