import { expect, test, type Page } from '@playwright/test';
import type { UiUpdate } from '../../src/generated';
import { boot, canvasBox, frames, state } from '../helpers';

/**
 * The switch "EN | IT" with work open (M9, T9): the interface is drawn again in place, nothing is mounted again. The
 * visits start in Italian (`it`) and pass to English by the switch.
 */
const full = (page: Page): Promise<UiUpdate> => state(page) as unknown as Promise<UiUpdate>;

/** What is left once the words are taken away: the undo history, the selection, the pieces and their geometry. */
const work = async (page: Page) => {
  const s = await full(page);
  return { history: s.history, selection: s.interaction?.selection, lines: s.lines, pieces: s.pieces?.pieces.map((p) => [p.id, p.name, p.areaMm2]), pattern: s.pattern?.revision };
};

/** From now on counts what must not happen: the canvas or the table taken out of the page, or an empty table. */
async function watchFlashes(page: Page): Promise<() => Promise<string[]>> {
  await page.evaluate(() => {
    const seen: string[] = [];
    (window as unknown as { __flashes: string[] }).__flashes = seen;
    new MutationObserver((list) => {
      for (const m of list) {
        if (m.type === 'attributes' && (m.target as Element).getAttribute('data-empty') === 'true') seen.push('empty table');
        for (const n of m.removedNodes)
          if (n instanceof Element)
            for (const id of ['viewport-canvas', 'pattern-table', 'print-bar', 'worn-switch'])
              if (n.matches(`[data-testid=${id}]`) || n.querySelector(`[data-testid=${id}]`) !== null) seen.push(id);
      }
    }).observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['data-empty'] });
  });
  return () => page.evaluate(() => (window as unknown as { __flashes: string[] }).__flashes);
}

const toEnglish = async (page: Page): Promise<void> => {
  await page.getByTestId('lang-en').click();
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await expect(page.getByTestId('mode-pattern')).toHaveText('Pattern');
  await frames(page, 4);
};

async function openExample(page: Page, name: string, extra = ''): Promise<string[]> {
  const errors = await boot(page, `e2e=1&lang=it&example=${name}${extra}`);
  await expect.poll(async () => (await full(page)).pieces?.pieces.length ?? 0, { timeout: 20_000 }).toBeGreaterThan(0);
  return errors;
}

const settled = (page: Page) =>
  expect.poll(async () => { const p = (await full(page)).pattern?.pieces ?? []; return p.length > 0 && p.every((q) => !q.stale); }, { timeout: 30_000 }).toBe(true);

/** Selects the first edge of the first piece on the table. */
async function selectEdge(page: Page): Promise<void> {
  const [first] = (await full(page)).pattern!.pieces;
  const edge = (await page.getByTestId(`edge-${first!.id}-0`).boundingBox())!;
  await page.mouse.click(edge.x + edge.width / 2, edge.y + edge.height / 2);
  await expect.poll(async () => (await full(page)).interaction?.selection?.type).toBe('edge');
}

test('the table keeps its zoom, the selected edge, the open print bar and the history', async ({ page }) => {
  const errors = await openExample(page, 'corpetto');
  await page.getByTestId('mode-pattern').click();
  await settled(page);
  await selectEdge(page);
  const table = (await page.getByTestId('pattern-table').boundingBox())!;
  await page.mouse.move(table.x + table.width / 2, table.y + table.height / 2);
  await page.mouse.wheel(0, -240);
  await frames(page, 6);
  const drawn = () => page.locator('.pt-svg > g').getAttribute('transform');
  let [before, zoom] = [await work(page), await drawn()];
  let flashes = await watchFlashes(page);
  await toEnglish(page);
  expect(await drawn()).toBe(zoom);
  expect(await work(page)).toEqual(before);
  expect(await flashes()).toEqual([]);

  await page.getByTestId('lang-it').click();
  await page.getByTestId('print-open').click();
  await page.getByTestId('print-paper-a0').click();
  await page.getByTestId('print-title').fill('Il mio corpetto');
  await expect.poll(async () => (await full(page)).pattern?.pages?.paper ?? null, { timeout: 30_000 }).toBe('a0');
  await settled(page);
  // The sheets come whole, whatever the zoom of the table was: here they have their own.
  await page.mouse.move(table.x + table.width / 2, table.y + table.height / 4);
  await page.mouse.wheel(0, -240);
  await frames(page, 6);
  [before, zoom] = [await work(page), await drawn()];
  flashes = await watchFlashes(page);
  await toEnglish(page);
  await expect(page.getByTestId('print-paper-a0')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('print-title')).toHaveValue('Il mio corpetto');
  expect(await drawn()).toBe(zoom);
  expect(await work(page)).toEqual(before);
  expect(await flashes()).toEqual([]);
  expect(errors).toEqual([]);
});

test('a name half typed goes on, in one undo step', async ({ page }) => {
  const errors = await openExample(page, 'corpetto');
  await page.getByTestId('mode-pieces').click();
  const piece = (await full(page)).pieces!.pieces[0]!;
  const field = page.getByTestId(`piece-${piece.id}-name`);
  const step = (await full(page)).history!.step;
  await field.fill('Busto');
  await toEnglish(page);
  await expect(field).toBeFocused();
  await expect(field).toHaveValue('Busto');
  await page.keyboard.type(' alto');
  await page.keyboard.press('Enter');
  await expect.poll(async () => (await full(page)).pieces!.pieces[0]!.name).toBe('Busto alto');
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await full(page)).pieces!.pieces[0]!.name).toBe(piece.name);
  expect((await full(page)).history!.step).toBe(step);
  expect((await full(page)).history!.canRedo).toBe(true);
  expect(errors).toEqual([]);
});

test('the selected line and its history survive', async ({ page }) => {
  const errors = await openExample(page, 'corpetto');
  await page.getByTestId('mode-lines').click();
  const curve = (await full(page)).lines!.curves[0]!.id;
  await page.evaluate((id) => (window as unknown as { __mouE2E: { dispatch(c: object): void } }).__mouE2E.dispatch({ type: 'selectCurve', id }), curve);
  await expect.poll(async () => JSON.stringify((await full(page)).interaction?.selection)).toContain('curve');
  const before = await work(page);
  expect(before.history!.canUndo).toBe(true);
  await toEnglish(page);
  expect(await work(page)).toEqual(before);
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await full(page)).lines!.curves.length).toBe(0);
  expect(errors).toEqual([]);
});

test('a falling garment goes on falling', async ({ page }) => {
  const errors = await openExample(page, 'gonna-ruota', '&addosso=si');
  const drape = async () => (await full(page)).drape?.state.type ?? 'none';
  await expect.poll(drape, { timeout: 30_000, intervals: [20] }).toBe('falling');
  await page.evaluate(() => {
    const w = window as unknown as { __mouE2E: { state(): UiUpdate }; __states: string[] };
    w.__states = [];
    const look = () => {
      w.__states.push(w.__mouE2E.state().drape?.state.type ?? 'none');
      requestAnimationFrame(look);
    };
    look();
  });
  const flashes = await watchFlashes(page);
  const box = await canvasBox(page);
  await toEnglish(page);
  expect(await canvasBox(page)).toEqual(box);
  await expect.poll(drape, { timeout: 60_000 }).toBe('still');
  const states = await page.evaluate(() => (window as unknown as { __states: string[] }).__states);
  expect(states[0], 'still falling at the switch').toBe('falling');
  expect([...new Set(states)]).toEqual(['falling', 'still']);
  expect(await flashes()).toEqual([]);
  expect(errors).toEqual([]);
});

/** Every word on the screen: the text, the tooltips, the labels and the placeholders. */
const words = (page: Page): Promise<string[]> =>
  page.evaluate(() => {
    const out: string[] = [];
    for (const el of document.querySelectorAll('.app *')) {
      if (el.closest('[data-testid=status-line], [data-testid=toasts], [data-testid=resume-bar]') !== null) continue;
      for (const n of el.childNodes) if (n.nodeType === Node.TEXT_NODE && n.textContent!.trim() !== '') out.push(n.textContent!);
      for (const a of ['title', 'aria-label', 'placeholder']) if (el.hasAttribute(a)) out.push(`${a}=${el.getAttribute(a)!}`);
    }
    return out;
  });

test('the switch says what a fresh start in that language says, in every mode', async ({ page }) => {
  const read = async () => {
    const out: Record<string, string[]> = {};
    for (const mode of ['body', 'lines', 'pieces', 'pattern'] as const) {
      await page.getByTestId(`mode-${mode}`).click();
      // The nine sizes are checked while the body panel is open: their sentences come as they are done.
      if (mode === 'body') await expect.poll(async () => (await full(page)).sizes?.checks.length ?? 0, { timeout: 30_000 }).toBe(9);
      if (mode === 'pattern') await settled(page);
      await frames(page, 8);
      out[mode] = await words(page);
    }
    return out;
  };
  await openExample(page, 'corpetto');
  await read(); // everything drawn once in Italian
  // On the table while it changes: what it keeps between two drawings is in the old language.
  await selectEdge(page);
  await toEnglish(page);
  const onTable = await words(page);
  await page.keyboard.press('Escape');
  const switched = await read();
  await boot(page, 'e2e=1&lang=en&example=corpetto');
  await expect.poll(async () => (await full(page)).pieces?.pieces.length ?? 0, { timeout: 20_000 }).toBeGreaterThan(0);
  const fresh = await read();
  expect(switched).toEqual(fresh);
  await selectEdge(page);
  await frames(page, 4);
  expect(onTable).toEqual(await words(page));
});

test('the choice is kept for the next visit, also over the language of the address', async ({ page }) => {
  await boot(page, 'e2e=1&lang=it');
  await expect(page.getByTestId('measure-waist-value')).toHaveValue('68,0');
  await toEnglish(page);
  await expect(page.getByTestId('measure-waist-value')).toHaveValue('68.0');
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await page.getByTestId('lang-it').click();
  await page.goto('/?e2e=1');
  await expect(page.locator('html')).toHaveAttribute('lang', 'it');
  await expect(page.getByTestId('lang-it')).toHaveAttribute('aria-pressed', 'true');
});

test('on a phone the switch is behind "More"', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 780 });
  await boot(page, 'e2e=1&lang=it');
  await expect(page.getByTestId('language')).toHaveCount(0);
  await page.getByTestId('more').click();
  await page.getByTestId('lang-en').click();
  await expect(page.getByTestId('mode-body')).toHaveText('Body');
  await expect(page.getByTestId('more-sheet')).toBeVisible();
});
