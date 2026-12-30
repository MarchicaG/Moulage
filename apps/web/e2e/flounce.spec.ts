import { readFileSync } from 'node:fs';
import { expect, test, type CDPSession, type Page } from '@playwright/test';
import type { DrapeView, HistoryView, InteractionView, PatternView } from '../src/generated';
import { boot, bootGolden, dispatch, frames, touch, type Pt, unfold } from './helpers';

/**
 * The flounce (M8, `docs/plans/M8-volant.md`, T8; "flounce" in the code) with the core for real: put on a hem, its two
 * handles dragged on the table and beside the garment worn, undone, taken away, opened again from a file.
 */

interface Hook {
  state(): { pattern?: PatternView; interaction: InteractionView; drape?: DrapeView; history: HistoryView };
  takeDocument(): string | null;
  takeSent(): { type: string; frame: number }[];
}

const core = (page: Page) => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state());
/** Depth, fullness and problem of the flounce, and how many of its rings are on the table. */
const flounce = async (page: Page) => {
  const p = (await core(page)).pattern;
  const own = p?.flounces?.[0];
  return own === undefined ? null : [own.depthMm, own.askedFullness, own.problem, (p?.extras ?? []).filter((e) => e.kind === 'flounce').length === own.rings];
};
const golden = (name: string): string => readFileSync(new URL(`../../../tests/golden/${name}/project.json`, import.meta.url), 'utf8');
const rings = '[data-testid^="table-extra-flounce-"]';

interface Device {
  down(p: Pt): Promise<void>;
  move(p: Pt): Promise<void>;
  up(): Promise<void>;
}
const mouse = (page: Page): Device => ({
  down: async (p) => {
    await page.mouse.move(p.x, p.y);
    await page.mouse.down();
  },
  move: (p) => page.mouse.move(p.x, p.y),
  up: () => page.mouse.up(),
});
const finger = (cdp: CDPSession): Device => ({
  down: (p) => touch(cdp, 'touchStart', [{ ...p, id: 1 }]),
  move: (p) => touch(cdp, 'touchMove', [{ ...p, id: 1 }]),
  up: () => touch(cdp, 'touchEnd', []),
});

async function toTable(page: Page): Promise<void> {
  await page.getByTestId('mode-pattern').click();
  await page.waitForFunction(
    () => {
      const p = (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern;
      return p !== undefined && p.pieces.length > 0 && p.pieces.every((q) => !q.stale && q.outline.count >= 3);
    },
    null,
    { timeout: 30_000 },
  );
  await frames(page, 8);
}

async function tapEdge(page: Page, device: Device, curve: number): Promise<void> {
  const p: Pt = await page.evaluate((curve) => {
    const el = document.querySelector(`[data-hit="edge"][data-curve="${curve}"][data-testid^="edge-"]`) as SVGPathElement;
    const p = el.getPointAtLength(el.getTotalLength() * 0.35).matrixTransform(el.getScreenCTM()!);
    return { x: p.x, y: p.y };
  }, curve);
  await device.down(p);
  await device.up();
  await frames(page, 4);
}

const middle = async (page: Page, id: string): Promise<Pt> => {
  const b = (await page.getByTestId(id).boundingBox())!;
  return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
};

/** Drags a handle by `by`; at most one `setFlounce` per frame goes out, whatever the pointer sends. */
async function drag(page: Page, device: Device, id: string, by: Pt, during?: () => Promise<void>): Promise<void> {
  const from = await middle(page, id);
  await sent(page);
  await device.down(from);
  // Three moves for every frame waited for.
  for (let i = 1; i <= 24; i++) {
    await device.move({ x: from.x + (by.x * i) / 24, y: from.y + (by.y * i) / 24 });
    if (i % 3 === 0) await frames(page, 1);
  }
  await frames(page, 3);
  await during?.();
  await device.up();
  await frames(page, 4);
  const perFrame = new Map<number, number>();
  for (const c of await sent(page)) if (c.type === 'setFlounce') perFrame.set(c.frame, (perFrame.get(c.frame) ?? 0) + 1);
  expect(perFrame.size, 'the drag sends something').toBeGreaterThan(0);
  expect(Math.max(...perFrame.values()), 'commands in one frame').toBe(1);
}

const sent = (page: Page) => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.takeSent());
const worn = async (page: Page) => (await core(page)).drape?.state.type ?? 'none';

/** On the hem of the circle skirt: line 1. */
async function wholeGesture(page: Page, device: Device, name: string, lang: 'it' | 'en', phone: boolean): Promise<void> {
  test.setTimeout(240_000);
  const shot = (what: string) => page.screenshot({ path: `test-results/flounce-${name}-${lang}-${what}.png` });
  const say = lang === 'en' ? { name: 'Flounce', medium: 'medium waves', many: 'many waves', eight: '8 cm' } : { name: 'Volant', medium: 'onde medie', many: 'tante onde', eight: '8 cm' };
  const errors = await boot(page, `e2e=1&ripresa=no&lang=${lang}`);
  await dispatch(page, { type: 'openExample', json: golden('gonna-ruota') });
  await toTable(page);

  // One tap puts it, with what a beginner would choose.
  await expect(page.getByTestId('flounce-switch')).toHaveCount(0);
  await tapEdge(page, device, 1);
  const chip = page.getByTestId('flounce-switch');
  await unfold(page, 'flounce-switch');
  await expect(chip).toContainText(say.name);
  await expect(chip).toHaveAttribute('aria-checked', 'false');
  await shot('1-offer');
  await chip.click();
  await expect(chip).toHaveAttribute('aria-checked', 'true');
  await expect.poll(() => flounce(page)).toEqual([80, 2, null, true]);
  await expect(page.getByTestId('flounce-size')).toHaveText(`${say.eight} · ${say.medium}`);
  await expect(page.locator(rings)).not.toHaveCount(0);
  // On a phone the rings are too small for a name: the letter is there.
  if (!phone) await expect(page.locator(rings).first()).toContainText(say.name);
  await frames(page, 8);
  await shot('2-on');

  // The depth, along the ring; one step of Annulla.
  await drag(page, device, 'flounce-handle-depth', await away(page, 'depth', 40), async () => {
    await expect(page.getByTestId('drag-readout')).toHaveText(/^\d+([.,]5)? cm$/);
    await shot('3-depth');
  });
  const deep = (await flounce(page))!;
  expect(deep[0]).toBeGreaterThan(80);
  expect(deep.slice(1)).toEqual([2, null, true]);
  await page.getByTestId('undo').click();
  await expect.poll(() => flounce(page)).toEqual([80, 2, null, true]);

  // The waves, sideways; one step too.
  await drag(page, device, 'flounce-handle-waves', await away(page, 'waves', phone ? 40 : 64), async () => {
    await expect(page.getByTestId('drag-readout')).toHaveText(say.many);
    await shot('4-waves');
  });
  const wavy = (await flounce(page))!;
  expect(wavy[0]).toBe(80);
  expect(wavy[1]).toBeCloseTo(phone ? 2.5 : 2.8, 1);
  await page.getByTestId('undo').click();
  await expect.poll(() => flounce(page)).toEqual([80, 2, null, true]);

  // Esc gives a drag up.
  if (!phone) {
    const at = await middle(page, 'flounce-handle-depth');
    const by = await away(page, 'depth', 40);
    await device.down(at);
    await device.move({ x: at.x + by.x, y: at.y + by.y });
    await expect.poll(async () => (await flounce(page))?.[0]).toBeGreaterThan(80);
    await page.keyboard.press('Escape');
    await expect.poll(() => flounce(page)).toEqual([80, 2, null, true]);
    await device.up();
  }

  // The deepest and fullest on the largest size is too much cloth for the body: there it is said, and that the pattern
  // has it.
  await dispatch(page, { type: 'applySize', size: 54, gesture: 900_101 });
  await dispatch(page, { type: 'setFlounce', curve: 1, flounce: { depthMm: 150, fullness: 3 }, gesture: 900_102 });
  await dispatch(page, { type: 'endGesture', gesture: 900_102 });
  await expect.poll(() => flounce(page)).toEqual([150, 3, null, true]);
  await page.getByTestId('mode-body').click();
  await page.getByTestId('worn-switch').click();
  await expect.poll(async () => (await core(page)).drape?.flounceLeftOut, { timeout: 60_000 }).toBe('tooLarge');
  await expect(page.getByTestId('flounce-left-out')).toHaveText(lang === 'en' ? /The pattern has it/ : /Nel cartamodello c’è/);
  await expect.poll(() => worn(page), { timeout: 150_000 }).toBe('still');
  await shot('5-left-out');

  // Taken away with one tap, and back with one Annulla.
  await page.getByTestId('worn-switch').click();
  await toTable(page);
  await page.getByTestId('undo').click();
  await expect.poll(() => flounce(page)).toEqual([80, 2, null, true]);
  await tapEdge(page, device, 1);
  await chip.click();
  await expect.poll(() => flounce(page)).toBeNull();
  await expect(page.locator(rings)).toHaveCount(0);
  await expect(page.getByTestId('flounce-handle-depth')).toHaveCount(0);
  await page.getByTestId('undo').click();
  await expect.poll(() => flounce(page)).toEqual([80, 2, null, true]);
  expect(errors).toEqual([]);
}

/** The dress with a flounce in its side seams, worn: the two handles are beside the garment, and the cloth follows. */
async function besideTheBody(page: Page, device: Device, name: string, lang: 'it' | 'en'): Promise<void> {
  test.setTimeout(240_000);
  const shot = (what: string) => page.screenshot({ path: `test-results/flounce-${name}-${lang}-${what}.png` });
  const errors = await boot(page, `e2e=1&ripresa=no&lang=${lang}`);
  await dispatch(page, { type: 'openExample', json: golden('abito') });
  await toTable(page);
  await tapEdge(page, device, 14);
  await unfold(page, 'flounce-switch');
  await page.getByTestId('flounce-switch').click();
  await expect.poll(() => flounce(page)).toEqual([80, 2, null, true]);
  await page.getByTestId('mode-body').click();
  await expect(page.getByTestId('flounce-sliders')).toHaveCount(0);
  await page.getByTestId('worn-switch').click();
  await expect(page.getByTestId('flounce-sliders')).toBeVisible();
  await expect.poll(() => worn(page), { timeout: 150_000 }).toBe('still');
  await expect(page.getByTestId('flounce-left-out')).toHaveCount(0);
  await shot('6-worn');

  // On a phone the panel scrolls under the body.
  await page.getByTestId('flounce-slider-waves').scrollIntoViewIfNeeded();
  for (const [part, value] of [['depth', 0], ['waves', 1]] as const) {
    const before = (await flounce(page))!;
    const track = (await page.getByTestId(`flounce-slider-${part}`).boundingBox())!;
    const share = part === 'depth' ? 0.3 : 0.34;
    const [x, y] = [track.x + track.width * share, track.y + track.height / 2];
    await sent(page);
    await device.down({ x, y });
    for (let i = 1; i <= 24; i++) {
      await device.move({ x: x + (track.width * 0.3 * i) / 24, y });
      if (i % 3 === 0) await frames(page, 1);
    }
    await device.up();
    await frames(page, 4);
    const log = (await sent(page)).filter((c) => c.type === 'setFlounce').map((c) => c.frame);
    expect(log.length, part).toBeGreaterThan(0);
    expect(new Set(log).size, 'one command per frame').toBe(log.length);
    const after = (await flounce(page))!;
    expect(after[value] as number).toBeGreaterThan(before[value] as number);
    expect(after[1 - value]).toBe(before[1 - value]);
    await expect.poll(() => worn(page), { timeout: 150_000 }).toBe('still');
    await shot(`7-worn-${part}`);
    await page.getByTestId('undo').click();
    await expect.poll(() => flounce(page)).toEqual(before);
  }
  expect(errors).toEqual([]);
}

/** `px` along the way a handle goes: from its middle to the outside of the ring, or sideways. */
async function away(page: Page, part: 'depth' | 'waves', px: number): Promise<Pt> {
  const [d, w] = [await middle(page, 'flounce-handle-depth'), await middle(page, 'flounce-handle-waves')];
  const len = Math.hypot(w.x - d.x, w.y - d.y);
  const side = { x: (w.x - d.x) / len, y: (w.y - d.y) / len };
  if (part === 'waves') return { x: side.x * px, y: side.y * px };
  // Out of the ring: away from its letter side, that is from the middle of its inner edge.
  const box = (await page.locator(rings).first().boundingBox())!;
  const out = { x: -side.y, y: side.x };
  const sign = (d.x - box.x - box.width / 2) * out.x + (d.y - box.y - box.height / 2) * out.y >= 0 ? 1 : -1;
  return { x: out.x * px * sign, y: out.y * px * sign };
}

test.describe('on a desktop', () => {
  test.use({ viewport: { width: 1440, height: 900 } });
  test('a flounce on a hem, in English', async ({ page }) => wholeGesture(page, mouse(page), 'desktop', 'en', false));
  test('a flounce on a hem, in Italian', async ({ page }) => wholeGesture(page, mouse(page), 'desktop', 'it', false));

  for (const lang of ['en', 'it'] as const) test(`its handles beside the garment worn, ${lang}`, async ({ page }) => besideTheBody(page, mouse(page), 'desktop', lang));

  test('saved and opened again it is the same', async ({ page }) => {
    const errors = await bootGolden(page, 'gonna-guidata');
    await toTable(page);
    await tapEdge(page, mouse(page), 1);
    await unfold(page, 'flounce-switch');
  await page.getByTestId('flounce-switch').click();
    await expect.poll(() => flounce(page)).toEqual([80, 2, null, true]);
    await drag(page, mouse(page), 'flounce-handle-waves', await away(page, 'waves', 40));
    const before = await flounce(page);
    await dispatch(page, { type: 'saveDocument' });
    await frames(page, 4);
    const json = (await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.takeDocument()))!;
    expect(json).toContain('"flounces"');
    await boot(page, 'e2e=1&ripresa=no');
    await dispatch(page, { type: 'loadDocument', json });
    await toTable(page);
    await expect.poll(() => flounce(page)).toEqual(before);
    await expect(page.locator(rings)).not.toHaveCount(0);
    expect(errors).toEqual([]);
  });

  test('where it cannot be, a sentence says why', async ({ page }) => {
    const errors = await bootGolden(page, 'abito');
    await toTable(page);
    const [chip, help] = [page.getByTestId('flounce-switch'), page.getByTestId('flounce-help')];
    // A dart has no switch.
    await tapEdge(page, mouse(page), 7);
    await expect(page.getByTestId('edge-readout')).toBeVisible();
    await expect(chip).toHaveCount(0);
    // The seam at the waist goes across the centre: the core says so before the tap.
    await tapEdge(page, mouse(page), 4);
    await unfold(page, 'flounce-switch');
    await chip.focus();
    await expect(chip).toBeDisabled();
    await expect(help).toHaveText(/centro del corpo/);
    await expect(page.locator(rings)).toHaveCount(0);
    expect((await core(page)).pattern?.flounces ?? []).toEqual([]);
    await page.screenshot({ path: 'test-results/flounce-why.png' });
    // The side seam can have it.
    await tapEdge(page, mouse(page), 14);
    await unfold(page, 'flounce-switch');
    await chip.click();
    await expect.poll(async () => (await core(page)).pattern?.flounces?.map((r) => [r.curve, r.problem, r.inSeam])).toEqual([[14, null, true]]);
    await page.getByTestId('ready-sewing-toggle').click();
    await expect(page.getByTestId('ready-sewing')).toContainText('Imbastiscilo su un lato della cucitura');
    await page.getByTestId('ready-sewing-toggle').click();
    await frames(page, 6);
    // One is enough: elsewhere it says which one it is.
    await tapEdge(page, mouse(page), 11);
    await unfold(page, 'flounce-switch');
    await chip.focus();
    await expect(chip).toBeDisabled();
    await expect(help).toHaveText(/ha già un volant, quello con la lettera [A-Z]/);
    await page.screenshot({ path: 'test-results/flounce-elsewhere.png' });
    // A tap on a handle finds it.
    const at = await middle(page, 'flounce-handle-depth');
    await page.mouse.click(at.x, at.y);
    await expect(chip).toHaveAttribute('aria-checked', 'true');
    expect(errors).toEqual([]);
  });
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });
  for (const lang of ['it', 'en'] as const) {
    test(`a flounce on a hem, ${lang}`, async ({ page }) => wholeGesture(page, finger(await page.context().newCDPSession(page)), 'phone', lang, true));
  }
  for (const lang of ['en', 'it'] as const) test(`its handles under the garment worn, ${lang}`, async ({ page }) => besideTheBody(page, finger(await page.context().newCDPSession(page)), 'phone', lang));
  test('beside the switches of a seam everything stays on the screen', async ({ page }) => {
    const errors = await bootGolden(page, 'gonna-guidata');
    await toTable(page);
    await tapEdge(page, finger(await page.context().newCDPSession(page)), 2);
    await unfold(page, 'flounce-switch');
  await page.getByTestId('flounce-switch').click();
    await expect.poll(() => flounce(page)).toEqual([80, 2, null, true]);
    await frames(page, 6);
    const boxes = [];
    for (const id of ['zip-switch', 'slit-switch', 'pocket-switch', 'flounce-switch']) {
      const b = (await page.getByTestId(id).boundingBox())!;
      expect(b.x >= 0 && b.x + b.width <= 390, id).toBe(true);
      boxes.push(b);
    }
    expect(new Set(boxes.map((b) => Math.round(b.y))).size, 'two rows at most, once "More" is open').toBeLessThanOrEqual(2);
    for (const [i, a] of boxes.entries()) for (const b of boxes.slice(i + 1)) expect(a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y).toBe(true);
    await page.screenshot({ path: 'test-results/flounce-phone-seam.png' });
    // In Linee, on the body: the switch, and where its handles are.
    await page.getByTestId('mode-lines').click();
    await dispatch(page, { type: 'selectCurve', id: 1 });
    await expect(page.getByTestId('flounce-help')).toBeVisible();
    await page.screenshot({ path: 'test-results/flounce-phone-lines.png' });
    await dispatch(page, { type: 'selectCurve', id: 2 });
    await frames(page, 6);
    await page.screenshot({ path: 'test-results/flounce-phone-lines-seam.png' });
    expect(errors).toEqual([]);
  });
});
