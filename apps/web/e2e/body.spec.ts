import { expect, test } from '@playwright/test';
import type { UiUpdate } from '../src/generated';
import { anchors, anchorsOff, bodyPixels, boot, canvasBox, frames } from './helpers';

test('sizes 38 then 54 widen the silhouette at the hips, and one undo goes back to 38', async ({ page }) => {
  const errors = await boot(page);
  const box = await canvasBox(page);
  // The hip row: 60% of the way from the waist to the crotch, fixed from the 42 and used for all sizes.
  const a = await anchors(page);
  const row = a.waistFront!.y + 0.6 * (a.crotch!.y - a.waistFront!.y) - box.y;
  await anchorsOff(page);

  await page.getByTestId('size-38').click();
  await expect(page.getByTestId('size-38')).toHaveAttribute('aria-pressed', 'true');
  await frames(page, 6);
  const w38 = await bodyPixels(page, row);
  await page.getByTestId('size-54').click();
  await expect(page.getByTestId('size-54')).toHaveAttribute('aria-pressed', 'true');
  await frames(page, 6);
  const w54 = await bodyPixels(page, row);
  expect(w38, '38 has a silhouette').toBeGreaterThan(20);
  expect(w54, `54 (${w54} px) wider than 38 (${w38} px)`).toBeGreaterThan(w38 * 1.15);

  await page.getByTestId('undo').click();
  await expect(page.getByTestId('size-38')).toHaveAttribute('aria-pressed', 'true');
  await frames(page, 6);
  expect(Math.abs((await bodyPixels(page, row)) - w38)).toBeLessThanOrEqual(2);
  expect(errors).toEqual([]);
});

test('the waist slider changes the value in one undo step', async ({ page }) => {
  await boot(page);
  const slider = page.getByTestId('measure-waist-slider');
  const value = page.getByTestId('measure-waist-value');
  await expect(value).toHaveValue('68,0');
  await slider.scrollIntoViewIfNeeded(); // the ease control above pushes the slider down the panel
  const box = (await slider.boundingBox())!;
  const y = box.y + box.height / 2;
  await page.mouse.move(box.x + box.width / 2, y);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.7, y, { steps: 6 });
  await page.mouse.move(box.x + box.width * 0.85, y, { steps: 6 });
  await page.mouse.up();
  await expect(value).not.toHaveValue('68,0');
  await page.getByTestId('undo').click();
  await expect(value).toHaveValue('68,0');
  await expect(page.getByTestId('undo')).toBeDisabled(); // the whole drag was one step
});

test('the Manichino switch is on, turns the form off in one step and undo brings it back', async ({ page }) => {
  const errors = await boot(page);
  const sw = page.getByTestId('form-switch');
  await expect(sw).toHaveAttribute('aria-checked', 'true');
  expect((await avatarForm(page))).toBe(1);
  await sw.click();
  await expect(sw).toHaveAttribute('aria-checked', 'false');
  expect(await avatarForm(page)).toBe(0);
  await page.getByTestId('undo').click();
  await expect(sw).toHaveAttribute('aria-checked', 'true');
  expect(await avatarForm(page)).toBe(1);
  await expect(page.getByTestId('undo')).toBeDisabled();
  expect(errors).toEqual([]);
});

const avatarForm = (page: import('@playwright/test').Page): Promise<number> =>
  page.evaluate(() => (window as unknown as { __mouE2E: { state(): { avatar: { form: number } } } }).__mouE2E.state().avatar.form);

test('a measure can be typed: Enter takes it in one undo step, Esc does not, past the end it stops and says so', async ({ page }) => {
  const errors = await boot(page);
  const value = page.getByTestId('measure-waist-value');
  const core = () => page.evaluate(() => (window as unknown as { __mouE2E: { state(): UiUpdate } }).__mouE2E.state().avatar!.measurements.find((m) => m.key === 'waist')!.valueMm);
  await value.click();
  await page.keyboard.type('71,3');
  await expect.poll(core).toBe(680); // not while it is typed: 7 cm is no waist
  await page.keyboard.press('Enter');
  await expect.poll(core).toBe(713);
  await expect(value).toHaveValue('71,3');
  await expect(value).not.toBeFocused();

  await value.click();
  await page.keyboard.type('90');
  await page.keyboard.press('Escape');
  await expect(value).toHaveValue('71,3');
  await value.blur();
  expect(await core()).toBe(713);

  await value.click();
  await page.keyboard.type('713');
  await page.keyboard.press('Tab');
  await expect(page.getByTestId('measure-waist-limit')).toHaveText(/^Al massimo può essere \d+,\d cm$/);
  const max = Number(await page.getByTestId('measure-waist-slider').getAttribute('max'));
  await expect.poll(core).toBe(max * 10);

  await page.getByTestId('undo').click();
  await expect(value).toHaveValue('71,3');
  await page.getByTestId('undo').click();
  await expect(value).toHaveValue('68,0');
  expect(errors).toEqual([]);
});
