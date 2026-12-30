import { expect, test, type Page } from '@playwright/test';
import { CENTRE_BACK } from '../src/generated';
import { anchors, anchorsOff, boot, bootGolden, dispatch, frames, state, unfold } from './helpers';

/** On a phone the garment on the body stays in sight: what is touched stands under it, and the table keeps its handles clear. */
test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

const box = async (page: Page, testid: string) => (await page.getByTestId(testid).first().boundingBox())!;

test('a seam selected on the body leaves the body free and where it was', async ({ page }) => {
  const errors = await bootGolden(page, 'gonna-piega');
  await page.getByTestId('mode-lines').tap();
  await dispatch(page, { type: 'cameraView', view: 'back' });
  await page.waitForTimeout(600);
  const a = await anchors(page);
  await anchorsOff(page);
  const canvas = await box(page, 'viewport-canvas');
  for (const id of ['mirror-switch', 'rotate-strip']) expect((await box(page, id)).y, id).toBeGreaterThanOrEqual(canvas.y + canvas.height);

  await page.touchscreen.tap(a.waistBack!.x, a.waistBack!.y + (a.crotch!.y - a.waistBack!.y) * 0.45);
  await expect(page.getByTestId('ctx-centre')).toBeVisible();
  await unfold(page, 'slit-switch');
  await expect(page.getByTestId('slit-switch')).toBeEnabled({ timeout: 10_000 });
  for (const id of ['zip-switch', 'slit-switch']) {
    await page.getByTestId(id).tap();
    await expect(page.getByTestId(id)).toHaveAttribute('aria-checked', 'true');
  }
  await frames(page, 4);
  for (const id of ['zip-switch', 'slit-switch', 'zip-help', 'slit-help', 'ctx-centre']) {
    if ((await page.getByTestId(id).count()) > 0) expect((await box(page, id)).y, id).toBeGreaterThan(a.sole!.y);
  }
  expect(await box(page, 'viewport-canvas')).toEqual(canvas);
  expect((await anchors(page)).sole!.y).toBeCloseTo(a.sole!.y, 0);
  expect(errors).toEqual([]);
});

for (const height of [844, 640]) {
  test(`the handles of the table are clear of the switches, ${height} px high`, async ({ page }) => {
    await page.setViewportSize({ width: 390, height });
    const errors = await boot(page, 'e2e=1&ripresa=no&esempio=pantaloni');
    await page.getByTestId('mode-pattern').tap();
    await expect(page.locator(`[data-hit="edge"][data-curve="${CENTRE_BACK}"]`).first()).toBeAttached({ timeout: 30_000 });
    await frames(page, 8);
    // The outer side seam: zip, slit and pocket.
    for (const curve of [3, 4]) {
      const at = await page.evaluate((c) => {
        const e = document.querySelector<SVGPathElement>(`path[data-hit="edge"][data-curve="${c}"]`)!;
        const p = e.getPointAtLength(e.getTotalLength() * 0.45).matrixTransform(e.getScreenCTM()!);
        return { x: p.x, y: p.y };
      }, curve);
      await page.touchscreen.tap(at.x, at.y);
      await unfold(page, 'zip-switch');
      await expect.poll(async () => (await state(page)).interaction.selection).toMatchObject({ type: 'edge', curve });
      await frames(page, 3);
      const tops = await page.locator('.edge-tools .zip-switch').evaluateAll((all) => all.map((e) => e.getBoundingClientRect().top));
      expect(new Set(tops.map(Math.round)).size, 'one row').toBe(1);
      const lowest = await page.locator('.pt-handle-hit + circle').evaluateAll((all) => Math.max(...all.map((e) => e.getBoundingClientRect().bottom)));
      expect(tops[0]! - lowest).toBeGreaterThanOrEqual(16);
    }
    expect(errors).toEqual([]);
  });
}
