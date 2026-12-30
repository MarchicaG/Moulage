import { expect, test } from '@playwright/test';
import { boot, dispatch, frames, state } from './helpers';

/**
 * A lengthened hem said on the body (M4-T34, D98), the core for real: the example "Abito" at 38
 * has the hem of its skirt band (line 11) lengthened by 500 mm and opened in a fan. The core
 * says so in its view of the lines, and the contextual bar of Linee says it in words when the
 * line is selected; a line without a drop says nothing. The fringe itself is checked in pixels
 * by `crates/mou-core/tests/fringe_pixels.rs`.
 */
test('the lengthened hem of the dress is said beside its length (M4-T34)', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&esempio=abito');
  await page.getByTestId('size-38').click();
  await page.getByTestId('mode-lines').click();
  await expect.poll(async () => (await state(page)).lines.curves.find((c) => c.id === 11)?.dropMm).toBe(500);
  const hem = (await state(page)).lines.curves.find((c) => c.id === 11)!;
  expect(hem.fanDeg).toBe(45);

  await dispatch(page, { type: 'selectCurve', id: 11 });
  await expect(page.getByTestId('ctx-hem')).toHaveText('+50 cm · a ruota');
  await expect(page.getByTestId('ctx-hem')).toHaveAttribute('title', 'Da questa linea il capo scende ancora di 50 cm. In fondo si apre a ruota.');

  const plain = (await state(page)).lines.curves.find((c) => c.dropMm === 0 && c.fanDeg === null);
  expect(plain, 'a line without a drop').toBeDefined();
  await dispatch(page, { type: 'selectCurve', id: plain!.id });
  await expect(page.getByTestId('ctx-length')).toBeVisible();
  await expect(page.getByTestId('ctx-hem')).toHaveCount(0);
  await frames(page, 2);
  expect(errors).toEqual([]);
});
