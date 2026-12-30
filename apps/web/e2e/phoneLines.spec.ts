import { expect, test, type Page } from '@playwright/test';
import type { UiUpdate } from '../src/generated';
import { anchors, boot, dispatch, frames, touch, type Pt } from './helpers';

/**
 * A dart begun with a finger beside the side line of a dress, on a phone: it pulled the side away and the front and the
 * back became one piece. A drag draws; only a line a finger tapped moves, and the hint says so.
 */
test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

const state = (page: Page): Promise<UiUpdate> => page.evaluate(() => (window as unknown as { __mouE2E: { state(): UiUpdate } }).__mouE2E.state());
const lengths = async (page: Page) => (await state(page)).lines!.curves.map((c) => [c.id, Math.round(c.lengthMm)]);
const areas = async (page: Page) => (await state(page)).pieces!.pieces.map((p) => [p.id, p.status.type, Math.round(p.areaMm2 / 100)]);

/** A finger on the glass from `points[0]` through the others. */
async function finger(page: Page, ...points: Pt[]): Promise<void> {
  const cdp = await page.context().newCDPSession(page);
  await touch(cdp, 'touchStart', [{ id: 1, ...points[0]! }]);
  await frames(page, 3);
  for (let k = 1; k < points.length; k++) {
    const [a, b] = [points[k - 1]!, points[k]!];
    for (let i = 1; i <= 12; i++) {
      await touch(cdp, 'touchMove', [{ id: 1, x: a.x + ((b.x - a.x) * i) / 12, y: a.y + ((b.y - a.y) * i) / 12 }]);
      await frames(page, 1);
    }
  }
  await touch(cdp, 'touchEnd', []);
  await frames(page, 4);
}

test('a dart begun beside the side is a dart; a tapped line moves', async ({ page }) => {
  const errors = await boot(page);
  await page.getByTestId('guide-alone').tap();
  await page.getByTestId('mode-lines').tap();
  for (const line of ['neckBase', 'shoulderLineL', 'armholeL', 'hips', 'sideL', 'waist']) await dispatch(page, { type: 'traceReference', line });
  await expect.poll(async () => (await lengths(page)).length).toBe(6);
  await page.getByTestId('mode-pieces').tap();
  await frames(page, 6);
  let at = await anchors(page);
  await finger(page, { x: at.waistFront!.x + 15, y: at.waistFront!.y - 25 });
  await page.getByTestId('more').tap();
  await page.getByTestId('view-back').tap();
  await frames(page, 6);
  at = await anchors(page);
  await finger(page, { x: at.waistBack!.x + 15, y: at.waistBack!.y - 25 });
  await expect.poll(async () => (await areas(page)).map((p) => p[1])).toEqual(['ok', 'ok']);
  const [pieces, lines] = [await areas(page), await lengths(page)];

  await page.getByTestId('mode-lines').tap();
  await page.getByTestId('more').tap();
  await page.getByTestId('view-front').tap();
  await frames(page, 6);
  const hint = page.getByTestId('move-hint');
  await expect(hint).toHaveText('Tocca una linea per selezionarla, poi trascinala per spostarla.');
  at = await anchors(page);
  const apex = at.bustApexL!;
  const [from, to] = [
    { x: apex.x - 3, y: apex.y + 3 },
    { x: apex.x - 5, y: at.waistFront!.y + 1 },
  ];
  await finger(page, from, to);
  await expect.poll(async () => (await lengths(page)).length).toBe(7);
  expect((await lengths(page)).slice(0, 6), 'no line moved').toEqual(lines);
  expect(await areas(page), 'the front and the back are still two').toEqual(pieces);
  expect((await state(page)).lines!.curves[6]!.innerCutMm, 'a dart').toBeGreaterThan(10);

  // The dart just drawn is not pulled by a finger that nobody tapped it with; once tapped, it is.
  const middle = { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 };
  await finger(page, middle);
  await expect.poll(async () => (await state(page)).interaction!.selection?.type).toBe('curve');
  await expect(hint, 'the bar of the line is there').toHaveCount(0);
  await finger(page, from, { x: from.x - 14, y: from.y + 4 });
  await expect.poll(async () => (await state(page)).history!.undoLabel?.type).toBe('moveNode');
  expect((await lengths(page)).length).toBe(7);
  expect((await lengths(page)).slice(0, 6)).toEqual(lines);
  // Whoever has moved a line is not told again.
  await finger(page, { x: 30, y: 200 });
  await expect.poll(async () => (await state(page)).interaction!.selection).toBeNull();
  await expect(hint).toHaveCount(0);
  expect(errors).toEqual([]);
});
