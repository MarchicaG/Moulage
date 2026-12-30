import { expect, test, type Page } from '@playwright/test';
import type { InteractionView, PatternView } from '../src/generated';
import { bootGolden, frames, state, type Pt, unfold } from './helpers';

/**
 * The finish of a neckline, bias strip, facing or shirt collar (M10, `docs/plans/M10-colletto.md`). First on the sample
 * blouse without the core (`?tavolo=finto&camicia=1`): how it looks. Then with the core for real.
 */

interface Hook {
  state(): { pattern?: PatternView; interaction: InteractionView };
  client: { select(s: object): void; dispatched: { type: string; gesture?: number }[] };
}

const core = (page: Page) => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state());
const pieceOfCollar = '[data-testid^="table-extra-collar"]';
const PHONE = { width: 390, height: 844 };
const DESKTOP = { width: 1440, height: 900 };

async function bootShirt(page: Page, query: string, piece: number, curve: number): Promise<void> {
  await page.goto(`/?tavolo=finto&camicia=1&${query}`);
  await page.waitForFunction(() => document.documentElement.dataset.mouStatus === 'ready');
  await page.evaluate(([p, c]) => (window as unknown as { __mouE2E: Hook }).__mouE2E.client.select({ type: 'edge', piece: p, curve: c }), [piece, curve] as const);
  await frames(page, 4);
}

const box = async (page: Page, id: string) => (await page.getByTestId(id).boundingBox())!;

for (const [name, viewport] of [['desktop', DESKTOP], ['phone', PHONE], ['narrow phone', { width: 320, height: 640 }]] as const) {
  test.describe(`the choice on a ${name}, without the core`, () => {
    test.use({ viewport, hasTouch: name !== 'desktop' });
    for (const lang of ['it', 'en'] as const) {
      test(`keeps its place whatever is chosen, and nothing is cut (${lang})`, async ({ page }) => {
        await bootShirt(page, `lang=${lang}`, 0, 0);
        await expect(page.getByTestId('facing-row')).toHaveCount(0);
        const ids = ['finish-bias', 'finish-facing', 'finish-collar', 'flounce-switch'];
        await unfold(page, 'flounce-switch');
        const places = async () => Promise.all(ids.map((id) => box(page, id)));
        const before = await places();
        for (const [i, b] of before.entries()) {
          expect(b.x).toBeGreaterThanOrEqual(0);
          expect(b.x + b.width).toBeLessThanOrEqual(viewport.width);
          if (i > 0) expect(b.x).toBeGreaterThanOrEqual(before[i - 1]!.x + before[i - 1]!.width - 1);
          if (name !== 'desktop') expect(Math.min(b.width, b.height)).toBeGreaterThanOrEqual(44);
        }
        // Said before the tap.
        await expect(page.getByTestId('collar-help')).toContainText(lang === 'en' ? 'The collar adds buttons at the front.' : 'Il colletto aggiunge i bottoni sul davanti.');
        for (const id of ['finish-facing', 'finish-collar', 'finish-bias']) {
          await page.getByTestId(id).click();
          await expect(page.getByTestId(id)).toHaveAttribute('aria-pressed', 'true');
          await expect(page.locator('.neck-choice [aria-pressed="true"]')).toHaveCount(1);
          expect(await places()).toEqual(before);
          const cut = await page.evaluate(() => [...document.querySelectorAll('.collar-row *')].filter((e) => e.scrollWidth > e.clientWidth + 1 && e.clientWidth > 0).length);
          expect(cut).toBe(0);
          await expect(page.locator(pieceOfCollar)).toHaveCount(id === 'finish-collar' ? 2 : 0);
        }
        // Three taps, three gestures, each closed.
        const sent = await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.client.dispatched.filter((c) => c.gesture !== undefined));
        expect(new Set(sent.map((c) => c.gesture)).size).toBe(3);
        expect(sent.filter((c) => c.type === 'endGesture')).toHaveLength(3);
      });
    }

    test('the zip that lets the wearer in is one tap away, as high as a finger', async ({ page }) => {
      await bootShirt(page, 'lang=it&colletto=shutOut', 0, 0);
      const zip = page.getByTestId('collar-zip');
      const b = (await zip.boundingBox())!;
      expect(b.x).toBeGreaterThanOrEqual(0);
      expect(b.x + b.width).toBeLessThanOrEqual(viewport.width);
      if (name !== 'desktop') expect(b.height).toBeGreaterThanOrEqual(44);
      await page.screenshot({ path: `test-results/collar-zip-${viewport.width}.png` });
      await zip.click();
      await expect(zip).toHaveCount(0);
      await page.getByTestId('finish-collar').click();
      await expect(page.getByTestId('finish-collar')).toHaveAttribute('aria-pressed', 'true');
    });

    test('a collar that cannot go says why, also beside a facing', async ({ page }) => {
      const why = 'This neckline is too far from the neck: the collar would stand away. Trace the base of the neck, or use a facing.';
      await bootShirt(page, 'lang=en&colletto=wide', 0, 0);
      const collar = page.getByTestId('finish-collar');
      await expect(collar).toHaveAttribute('aria-disabled', 'true');
      await expect(page.getByTestId('collar-help')).toHaveText(why);
      await page.getByTestId('finish-facing').click();
      await expect(page.getByTestId('collar-help')).toContainText('6 cm wide.');
      // Greyed for assistive technology too, but a finger can ask.
      await collar.click({ force: true });
      await expect(page.getByTestId('collar-help')).toHaveText(why);
      await expect(page.getByTestId('finish-facing')).toHaveAttribute('aria-pressed', 'true');
      await expect(page.locator(pieceOfCollar)).toHaveCount(0);
    });
  });
}

// ---- with the core ------------------------------------------------------------------------

async function openTable(page: Page, golden: string): Promise<string[]> {
  const errors = await bootGolden(page, golden);
  await page.getByTestId('mode-pattern').click();
  await expect.poll(async () => (await core(page)).pattern?.faceable?.length ?? 0, { timeout: 30_000 }).toBeGreaterThan(0);
  await frames(page, 8);
  return errors;
}

/** Taps the edge of line `curve` half way, on the table. */
async function tapEdge(page: Page, curve: number): Promise<void> {
  const p: Pt = await page.evaluate((curve) => {
    const el = document.querySelector(`[data-hit="edge"][data-curve="${curve}"][data-testid^="edge-"]`) as SVGPathElement;
    const p = el.getPointAtLength(el.getTotalLength() * 0.5).matrixTransform(el.getScreenCTM()!);
    return { x: p.x, y: p.y };
  }, curve);
  await page.mouse.click(p.x, p.y);
  await frames(page, 4);
}

test.describe('with the core', () => {
  test.use({ viewport: DESKTOP });

  test('the choice is there only where the core offers a collar, and elsewhere the facing keeps its switch', async ({ page }) => {
    const errors = await openTable(page, 'camicetta');
    const { faceable = [], collarable = [], collars = [] } = (await core(page)).pattern!;
    // `camicetta` may come with its collar one day (T9): its neckline is offered or taken.
    for (const curve of faceable) {
      await tapEdge(page, curve);
      const choice = collarable.includes(curve) || collars.some((c) => c.curve === curve) ? 1 : 0;
      await expect(page.getByTestId('collar-row')).toHaveCount(choice);
      await expect(page.getByTestId('facing-row')).toHaveCount(1 - choice);
    }
    expect(errors).toEqual([]);
  });

  // The blouse opens down the front already; on the dress the tap adds the buttons.
  for (const [garment, adds] of [['camicetta', false], ['abito', true]] as const) {
    test(`one tap puts the collar${adds ? ' and the buttons' : ''}, one Annulla takes it away (${garment})`, async ({ page }) => {
      const errors = await openTable(page, garment);
      const curve = (await core(page)).pattern!.collarable![0]!;
      const laps = async () => (await core(page)).pattern?.laps?.length ?? 0;
      const lapsBefore = await laps();
      await tapEdge(page, curve);
      expect((await core(page)).interaction.collar).toMatchObject({ curve, addsButtons: adds, problem: null });
      if (adds) await expect(page.getByTestId('collar-help')).toContainText('Il colletto aggiunge i bottoni sul davanti.');
      await page.getByTestId('finish-collar').click();
      await expect(page.getByTestId('finish-collar')).toHaveAttribute('aria-pressed', 'true');
      // The stand and the collar, and the letter on the neckline.
      await expect(page.locator(pieceOfCollar)).toHaveCount(2);
      await expect(page.locator('[data-testid^="seam-label-collar-"]')).not.toHaveCount(0);
      if (adds) await expect.poll(laps).toBeGreaterThan(lapsBefore);
      else expect(await laps()).toBe(lapsBefore);
      expect((await core(page)).pattern!.collars).toMatchObject([{ curve, problem: null }]);
      await page.screenshot({ path: `test-results/collar-1-${garment}.png` });
      await page.getByTestId('undo').click();
      await expect(page.locator(pieceOfCollar)).toHaveCount(0);
      await expect.poll(laps).toBe(lapsBefore);
      await expect(page.getByTestId('finish-bias')).toHaveAttribute('aria-pressed', 'true');
      expect(errors).toEqual([]);
    });
  }

  test('the jumpsuit: the collar would shut the wearer out, the zip and then the collar do not', async ({ page }) => {
    const errors = await openTable(page, 'tuta');
    const curve = (await core(page)).pattern!.collarable![0]!;
    const verdict = async () => (await core(page)).pattern?.entry?.verdict;
    await tapEdge(page, curve);
    const collar = page.getByTestId('finish-collar');
    await expect(collar).toHaveAttribute('aria-disabled', 'true');
    await expect(page.getByTestId('collar-help')).toContainText('il capo non si infilerebbe più');
    await page.screenshot({ path: 'test-results/collar-tuta.png' });
    await page.getByTestId('collar-zip').click();
    await expect(collar).not.toHaveAttribute('aria-disabled', 'true');
    expect(await verdict()).toBe('yes');
    await collar.click();
    await expect(page.locator(pieceOfCollar)).toHaveCount(2);
    await expect.poll(verdict).toBe('yes');
    await page.getByTestId('undo').click();
    await page.getByTestId('undo').click();
    await expect(collar).toHaveAttribute('aria-disabled', 'true');
    expect(errors).toEqual([]);
  });

  test('from the facing to the collar and back, one step of Annulla each', async ({ page }) => {
    const errors = await openTable(page, 'camicetta');
    const curve = (await core(page)).pattern!.collarable![0]!;
    const has = async () => {
      const p = (await core(page)).pattern!;
      return [p.facings?.length ?? 0, p.collars?.length ?? 0];
    };
    await tapEdge(page, curve);
    await page.getByTestId('finish-facing').click();
    await expect.poll(has).toEqual([1, 0]);
    await page.getByTestId('finish-collar').click();
    await expect.poll(has).toEqual([0, 1]);
    await page.getByTestId('finish-facing').click();
    await expect.poll(has).toEqual([1, 0]);
    await page.getByTestId('undo').click();
    await expect.poll(has).toEqual([0, 1]);
    await page.getByTestId('undo').click();
    await expect.poll(has).toEqual([1, 0]);
    await page.getByTestId('undo').click();
    await expect.poll(has).toEqual([0, 0]);
    expect((await state(page)).history.canUndo).toBe(true);
    expect(errors).toEqual([]);
  });
});
