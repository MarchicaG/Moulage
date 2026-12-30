import { expect, test, type CDPSession, type Page } from '@playwright/test';

/** Boots the app (`?dev=1` adds the interaction line used below) and fails on any console error. */
async function boot(page: Page): Promise<string[]> {
  const errors: string[] = [];
  page.on('console', (m) => {
    if (m.type() === 'error') errors.push(m.text());
  });
  page.on('pageerror', (e) => errors.push(String(e)));
  await page.goto('/?dev=1');
  await page.waitForFunction(() => document.documentElement.dataset.mouStatus !== 'loading', null, { timeout: 10_000 });
  expect(await page.evaluate(() => document.documentElement.dataset.mouStatus)).toBe('ready');
  return errors;
}

const interaction = (page: Page) => page.getByTestId('dev-interaction');

async function canvasCenter(page: Page): Promise<{ x: number; y: number }> {
  const box = (await page.getByTestId('viewport-canvas').boundingBox())!;
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

test('the modes switch through the core, and the panel follows', async ({ page }) => {
  const errors = await boot(page);
  await expect(page.getByTestId('mode-body')).toHaveAttribute('aria-pressed', 'true');
  await expect(interaction(page)).toContainText('body');
  await expect(page.getByTestId('panel')).toBeVisible();
  await page.getByTestId('mode-lines').click();
  await expect(page.getByTestId('mode-lines')).toHaveAttribute('aria-pressed', 'true');
  await expect(interaction(page)).toContainText('lines');
  await expect(page.getByTestId('panel')).toHaveCount(0);
  await page.getByTestId('mode-body').click();
  await expect(page.getByTestId('panel')).toBeVisible();
  expect(errors).toEqual([]);
});

test('the view buttons and the strip send commands without errors', async ({ page }) => {
  const errors = await boot(page);
  for (const v of ['front', 'back', 'left', 'right']) await page.getByTestId(`view-${v}`).click();
  const strip = (await page.getByTestId('rotate-strip').boundingBox())!;
  const y = strip.y + strip.height / 2;
  await page.mouse.move(strip.x + 40, y);
  await page.mouse.down();
  await page.mouse.move(strip.x + strip.width - 40, y, { steps: 6 });
  await page.mouse.up();
  await page.mouse.wheel(0, -200);
  await page.waitForTimeout(100);
  expect(errors).toEqual([]);
});

test('a drag on the canvas is a pointer gesture of the core, closed by up and by Escape', async ({ page }) => {
  const errors = await boot(page);
  await page.getByTestId('mode-lines').click();
  await expect(interaction(page)).toContainText('lines');
  const { x, y } = await canvasCenter(page);

  await page.mouse.move(x, y);
  await page.mouse.down();
  await expect(interaction(page)).toContainText('gesture');
  await page.mouse.move(x + 60, y + 20, { steps: 5 });
  await page.mouse.up();
  await expect(interaction(page)).toContainText('idle');

  await page.mouse.down();
  await expect(interaction(page)).toContainText('gesture');
  await page.keyboard.press('Escape');
  await expect(interaction(page)).toContainText('idle');
  await page.mouse.up();
  expect(errors).toEqual([]);
});

test('a window blur cancels the gesture in progress', async ({ page }) => {
  await boot(page);
  await page.getByTestId('mode-lines').click();
  const { x, y } = await canvasCenter(page);
  await page.mouse.move(x, y);
  await page.mouse.down();
  await expect(interaction(page)).toContainText('gesture');
  await page.evaluate(() => window.dispatchEvent(new Event('blur')));
  await expect(interaction(page)).toContainText('idle');
  await page.mouse.up();
});

test('the canvas has no context menu, no touch panning and no text selection', async ({ page }) => {
  await boot(page);
  const canvas = page.getByTestId('viewport-canvas');
  expect(await canvas.evaluate((el) => getComputedStyle(el).touchAction)).toBe('none');
  expect(await canvas.evaluate((el) => getComputedStyle(el).userSelect)).toBe('none');
  const prevented = await canvas.evaluate((el) => {
    const e = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    el.dispatchEvent(e);
    return e.defaultPrevented;
  });
  expect(prevented).toBe(true);
});

test('Cmd/Ctrl+Z undoes and Shift+Cmd/Ctrl+Z redoes the slider edit', async ({ page }) => {
  await boot(page);
  const slider = page.getByTestId('measure-waist-slider');
  const value = page.getByTestId('measure-waist-value');
  await slider.focus();
  await page.keyboard.press('ArrowRight');
  await expect(value).toHaveValue('68,5');
  await expect(page.getByTestId('undo')).toBeEnabled(); // the core has seen the edit
  const mod = process.platform === 'darwin' ? 'Meta' : 'Control';
  await page.keyboard.press(`${mod}+z`);
  await expect(value).toHaveValue('68,0');
  await expect(page.getByTestId('redo')).toBeEnabled();
  await page.keyboard.press(`${mod}+Shift+z`);
  await expect(value).toHaveValue('68,5');
});

test('the slider gesture closes on blur: the next step is a new undo step', async ({ page }) => {
  await boot(page);
  const slider = page.getByTestId('measure-waist-slider');
  const value = page.getByTestId('measure-waist-value');
  await slider.scrollIntoViewIfNeeded(); // the ease control above pushes the slider down the panel
  const box = (await slider.boundingBox())!;
  const y = box.y + box.height / 2;
  await page.mouse.move(box.x + box.width / 2, y);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.8, y, { steps: 6 });
  await page.evaluate(() => (document.activeElement as HTMLElement).blur());
  await page.mouse.up();
  const first = await value.inputValue();
  await slider.focus();
  await page.keyboard.press('ArrowRight');
  await page.getByTestId('undo').click();
  await expect(value).toHaveValue(first); // only the keyboard step is undone
  await page.getByTestId('undo').click();
  await expect(value).toHaveValue('68,0');
});

test('a size chip reshapes the body in one undo step; an unreachable value shows its warning', async ({ page }) => {
  const errors = await boot(page);
  const canvas = page.getByTestId('viewport-canvas');
  await expect(page.getByTestId('size-42')).toHaveAttribute('aria-pressed', 'true');
  await page.waitForTimeout(200);
  const before = await canvas.screenshot();
  await page.getByTestId('size-54').click();
  await expect(page.getByTestId('size-54')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('measure-bust-value')).toHaveValue('114,0');
  await page.waitForTimeout(200);
  expect((await canvas.screenshot()).equals(before)).toBe(false); // the body on screen changed
  await page.getByTestId('undo').click();
  await expect(page.getByTestId('size-42')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('measure-bust-value')).toHaveValue('88,0');
  await expect(page.getByTestId('undo')).toBeDisabled(); // the size was one step

  // The widest waist with the other measurements of a 42: measured, not reached.
  await expect(page.getByTestId('measure-waist-miss')).toHaveCount(0);
  await page.getByTestId('measure-waist-slider').focus();
  await page.keyboard.press('End');
  await expect(page.getByTestId('measure-waist-value')).toHaveValue('105,0');
  await expect(page.getByTestId('measure-waist-miss')).toBeVisible();
  await expect(page.getByTestId('size-42')).toHaveAttribute('aria-pressed', 'false');
  expect(errors).toEqual([]);
});

test('layout: panel on the right from 900 px, sheet at the bottom below; targets of 44 px', async ({ page }) => {
  await page.setViewportSize({ width: 1200, height: 800 });
  await boot(page);
  let panel = (await page.getByTestId('panel').boundingBox())!;
  let stage = (await page.getByTestId('viewport-canvas').boundingBox())!;
  expect(panel.x).toBeGreaterThanOrEqual(stage.x + stage.width - 1);
  await page.setViewportSize({ width: 600, height: 800 });
  await expect.poll(async () => (await page.getByTestId('panel').boundingBox())!.x).toBe(0);
  panel = (await page.getByTestId('panel').boundingBox())!;
  stage = (await page.getByTestId('viewport-canvas').boundingBox())!;
  expect(panel.y).toBeGreaterThanOrEqual(stage.y + stage.height - 1);
  expect(panel.width).toBeGreaterThanOrEqual(599);
  for (const id of ['mode-body', 'mode-lines', 'undo', 'redo', 'view-front', 'view-back', 'view-left', 'view-right', 'rotate-strip']) {
    const b = (await page.getByTestId(id).boundingBox())!;
    expect(b.height, id).toBeGreaterThanOrEqual(44);
    expect(b.width, id).toBeGreaterThanOrEqual(44);
  }
});

/** Dispatches raw touch points through the DevTools protocol, as a touchscreen would. */
async function touch(cdp: CDPSession, type: 'touchStart' | 'touchMove' | 'touchEnd', points: { x: number; y: number; id: number }[]) {
  await cdp.send('Input.dispatchTouchEvent', { type, touchPoints: points });
}

test.describe('touch', () => {
  test.use({ hasTouch: true });

  test('one finger is a gesture, a second finger ends it and pans instead', async ({ page }) => {
    const errors = await boot(page);
    const cdp = await page.context().newCDPSession(page);
    await page.getByTestId('mode-lines').tap();
    await expect(interaction(page)).toContainText('lines');
    const { x, y } = await canvasCenter(page);
    await touch(cdp, 'touchStart', [{ x, y, id: 1 }]);
    await expect(interaction(page)).toContainText('gesture');
    await touch(cdp, 'touchStart', [
      { x, y, id: 1 },
      { x: x + 80, y, id: 2 },
    ]);
    await expect(interaction(page)).toContainText('idle');
    await touch(cdp, 'touchMove', [
      { x: x + 20, y, id: 1 },
      { x: x + 140, y, id: 2 },
    ]);
    await touch(cdp, 'touchEnd', []);
    await page.waitForTimeout(100);
    await expect(interaction(page)).toContainText('idle');
    expect(errors).toEqual([]);
  });
});

test('body panel: eight measurement rows with values in cm', async ({ page }) => {
  const errors = await boot(page);
  for (const key of ['height', 'bust', 'underbust', 'waist', 'hips', 'shoulders', 'armLength', 'rise']) {
    await expect(page.getByTestId(`measure-${key}-slider`)).toBeVisible();
    await expect(page.getByTestId(`measure-${key}-value`)).toHaveValue(/^\d+,\d$/);
  }
  // Focusing a row lights its ring on the body and leaving turns it off: no errors either way.
  await page.getByTestId('measure-bust-slider').focus();
  await page.getByTestId('measure-waist-slider').focus();
  await page.getByTestId('measure-waist-slider').blur();
  expect(errors).toEqual([]);
});

test('Linee mode: one-line hint without lines, no bar or chip without selection, cursor on the canvas', async ({ page }) => {
  const errors = await boot(page);
  await expect(page.getByTestId('hint')).toHaveCount(0); // Corpo mode
  await page.getByTestId('mode-lines').click();
  await expect(page.getByTestId('hint')).toHaveText('Trascina sul corpo per tracciare una linea, o toccane una blu.');
  await expect(page.getByTestId('lines-bar')).toHaveCount(0);
  await expect(page.getByTestId('snap-chip')).toHaveCount(0);
  // The hint must not take the pointer from the canvas: a drag through it is a gesture.
  const hint = (await page.getByTestId('hint').boundingBox())!;
  await page.mouse.move(hint.x + hint.width / 2, hint.y + hint.height / 2);
  await page.mouse.down();
  await expect(interaction(page)).toContainText('gesture');
  await page.mouse.up();
  // A tap on the canvas selects nothing here (no line yet), so no bar appears.
  const { x, y } = await canvasCenter(page);
  await page.mouse.click(x, y);
  await expect(page.getByTestId('lines-bar')).toHaveCount(0);
  await page.getByTestId('mode-body').click();
  await expect(page.getByTestId('hint')).toHaveCount(0);
  expect(await page.getByTestId('viewport-canvas').evaluate((el) => (el as HTMLElement).style.cursor)).toBe('');
  expect(errors).toEqual([]);
});

test('the toasts area exists and the body panel no longer carries the rejection line', async ({ page }) => {
  await boot(page);
  await expect(page.getByTestId('toasts')).toBeAttached();
  await expect(page.getByTestId('rejected')).toHaveCount(0);
  await expect(page.getByTestId('toast')).toHaveCount(0);
});
