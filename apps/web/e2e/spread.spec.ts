import { expect, test, type CDPSession, type Page } from '@playwright/test';
import type { InteractionView, PatternEdgeView, PatternView, PiecesView } from '../src/generated';
import { boot, bootGolden, dispatch, frames, Pen, touch, type Pt } from './helpers';

/** Opening an edge on the table of the skirt of the examples, with the core for real (M3-T25). */

interface Hook {
  state(): { pattern?: PatternView; interaction?: InteractionView; pieces?: PiecesView };
}

/** A pointing device that goes in steps: the opening follows the finger, so the test reads between steps. */
interface Device {
  down(p: Pt): Promise<void>;
  move(p: Pt): Promise<void>;
  up(p: Pt): Promise<void>;
  tap(p: Pt): Promise<void>;
}

const mouseDevice = (page: Page): Device => ({
  down: async (p) => {
    await page.mouse.move(p.x, p.y);
    await page.mouse.down();
  },
  move: async (p) => {
    await page.mouse.move(p.x, p.y);
    await frames(page, 2);
  },
  up: async () => {
    await page.mouse.up();
    await frames(page, 3);
  },
  tap: async (p) => {
    await page.mouse.move(p.x, p.y);
    await page.mouse.down();
    await page.mouse.up();
    await frames(page, 1);
  },
});

const penDevice = (pen: Pen, page: Page): Device => ({
  down: async (p) => {
    await pen.hover(p);
    await pen.down(p);
  },
  move: async (p) => {
    await pen.move(p);
    await frames(page, 2);
  },
  up: async (p) => {
    await pen.up(p);
    await frames(page, 2);
  },
  tap: async (p) => {
    await pen.hover(p);
    await pen.down(p);
    await pen.up(p);
  },
});

const fingerDevice = (cdp: CDPSession, page: Page): Device => ({
  down: async (p) => {
    await touch(cdp, 'touchStart', [{ ...p, id: 1 }]);
  },
  move: async (p) => {
    await touch(cdp, 'touchMove', [{ ...p, id: 1 }]);
    await frames(page, 2);
  },
  up: async () => {
    await touch(cdp, 'touchEnd', []);
    await frames(page, 3);
  },
  tap: async (p) => {
    await touch(cdp, 'touchStart', [{ ...p, id: 1 }]);
    await touch(cdp, 'touchEnd', []);
    await frames(page, 1);
  },
});

const hook = <T>(page: Page, read: (h: Hook) => T): Promise<T> =>
  page.evaluate(
    `(${read.toString()})(window.__mouE2E)`,
  ) as Promise<T>;

const pattern = (page: Page): Promise<PatternView> => hook(page, (h) => h.state().pattern as PatternView);

/** The stretch of `piece` that is the hem (or the stretch along `curve`). */
async function edgeOf(page: Page, piece: number, which: 'hem' | 'waist'): Promise<PatternEdgeView> {
  const view = (await pattern(page)).pieces.find((p) => p.id === piece)!;
  const e = which === 'hem' ? view.edges.find((q) => q.hem) : view.edges.find((q) => q.kind === 'free' && !q.hem);
  return e!;
}

/** The garment of the examples flat on the table, none of its pieces stale. */
async function openTable(page: Page): Promise<void> {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.waitForFunction(
    () => ((window as unknown as { __mouE2E: Hook }).__mouE2E.state().pieces?.pieces ?? []).some((p) => p.status.type === 'ok'),
    null,
    { timeout: 30_000 },
  );
  await page.getByTestId('mode-pattern').click();
  await page.waitForFunction(
    () => {
      const p = (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern;
      return p !== undefined && p.pieces.length > 0 && p.pieces.every((q) => !q.stale && q.outline.count >= 3);
    },
    null,
    { timeout: 30_000 },
  );
  await frames(page, 6);
}

let gestureIds = 910_000;

/** Selects the edge along `curve` of `piece` as a tap on it does (the core selects it). */
async function selectEdge(page: Page, piece: number, curve: number): Promise<void> {
  const gesture = gestureIds++;
  const target = { type: 'edge', piece, curve };
  await dispatch(page, { type: 'patternPointer', phase: 'down', gesture, atMm: [0, 0], target });
  await dispatch(page, { type: 'patternPointer', phase: 'up', gesture, atMm: [0, 0], target });
  await frames(page, 3);
}

const centre = async (page: Page, testid: string): Promise<Pt> => {
  const b = (await page.getByTestId(testid).boundingBox())!;
  return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
};

/** The ratio of the stretches of `piece` along `curve`, as the table shows it. */
const spreadOf = async (page: Page, piece: number, curve: number): Promise<number> =>
  Math.max(...(await pattern(page)).pieces.find((p) => p.id === piece)!.edges.filter((e) => e.curve === curve).map((e) => e.spread));

/**
 * Pulls the handle `end` of the edge `curve` of `piece` outwards along the edge, 4 px at a time, until `done` says so
 * (or `limit` steps pass); the device is released at the end. Returns the steps taken.
 */
async function pull(page: Page, device: Device, piece: number, curve: number, end: 'first' | 'last', done: () => Promise<boolean>, limit = 150): Promise<number> {
  const first = await centre(page, `spread-handle-${piece}-first`);
  const last = await centre(page, `spread-handle-${piece}-last`);
  const from = end === 'last' ? last : first;
  const away = end === 'last' ? { x: last.x - first.x, y: last.y - first.y } : { x: first.x - last.x, y: first.y - last.y };
  const n = Math.hypot(away.x, away.y);
  const dir = { x: away.x / n, y: away.y / n };
  await device.down(from);
  let steps = 0;
  while (steps < limit && !(await done())) {
    steps++;
    await device.move({ x: from.x + dir.x * 4 * steps, y: from.y + dir.y * 4 * steps });
  }
  const at = { x: from.x + dir.x * 4 * steps, y: from.y + dir.y * 4 * steps };
  await device.up(at);
  return steps;
  void curve;
}

async function scenario(page: Page, make: () => Promise<Device>): Promise<void> {
  const errors = await boot(page, 'e2e=1&esempio=gonna');
  await openTable(page);
  const device = await make();
  const hem = await edgeOf(page, 0, 'hem');
  await selectEdge(page, 0, hem.curve);
  await expect(page.getByTestId('spread-handle-0-first')).toBeVisible();
  await expect(page.getByTestId('spread-handle-0-last')).toBeVisible();
  // At ×1 there is no reading about the opening.
  await expect(page.getByTestId('edge-readout')).not.toContainText('si apre');

  // Pull the handle at the side end of the hem until the skirt has opened a quarter of a circle: the garment's, which is four
  // pieces of fabric (the front on the fold, the back mirrored), so 22.5 degrees of fan for each.
  const hemOf = async () => (await edgeOf(page, 0, 'hem'));
  const quarter = async () => Math.abs((await hemOf()).wheelDeg - 90) < 1;
  const ends = ['last', 'first'] as const;
  let opened = false;
  for (const end of ends) {
    await pull(page, device, 0, hem.curve, end, quarter);
    opened = await quarter();
    if (opened) break;
    // The first end tried goes the wrong way (towards the fold, where the core finds nothing to open): back to ×1.
    await page.getByTestId('undo').click({ trial: false }).catch(() => {});
    await frames(page, 3);
  }
  expect(opened, 'the hem reaches a quarter of a circle').toBe(true);
  await frames(page, 4);
  const ratio = (await hemOf()).spread;
  const turn = (await hemOf()).turnDeg;
  const wheel = (await hemOf()).wheelDeg;
  expect(ratio).toBeGreaterThan(1.1);
  expect((await hemOf()).turnDeg, 'the fan of the piece').toBeCloseTo(22.5, 0);
  await expect(page.getByTestId('edge-readout')).toContainText('si apre di ');
  await expect(page.getByTestId('edge-readout')).toContainText('a ventaglio di 22,5°');
  await expect(page.getByTestId('edge-readout')).toContainText('un quarto di ruota');
  await expect(page.getByTestId('drag-readout')).toHaveCount(0);
  await page.screenshot({ path: 'test-results/spread-open.png' });

  // One step of Annulla for the whole drag.
  await page.getByTestId('undo').click();
  await expect.poll(() => spreadOf(page, 0, hem.curve)).toBe(1);
  await expect(page.getByTestId('edge-readout')).not.toContainText('si apre');
  await page.getByTestId('redo').click();
  await expect.poll(() => spreadOf(page, 0, hem.curve)).toBeCloseTo(ratio, 6);

  // The double tap on a handle goes back to ×1, and is a step of Annulla of its own.
  const grip = await centre(page, 'spread-handle-0-last');
  await device.tap(grip);
  await device.tap(grip);
  await expect.poll(() => spreadOf(page, 0, hem.curve)).toBe(1);
  await page.getByTestId('undo').click();
  // The opening comes back, the same one the table showed before the double tap (D59-C: it was x4.18 instead of x3.82 in M3-T25).
  await expect.poll(async () => (await hemOf()).spread).toBeCloseTo(ratio, 6);
  expect((await hemOf()).turnDeg).toBeCloseTo(turn, 6);
  expect((await hemOf()).wheelDeg).toBeCloseTo(wheel, 6);
  await expect(page.getByTestId('edge-readout')).toContainText('un quarto di ruota');
  expect(errors).toEqual([]);
}

test('mouse: the hem of the skirt is pulled open to a quarter of a circle, undone in one step, and a double tap closes it', async ({ page }) => {
  await scenario(page, async () => mouseDevice(page));
});

test('pen: the hem of the skirt is pulled open to a quarter of a circle, undone in one step, and a double tap closes it', async ({ page }) => {
  await scenario(page, async () => penDevice(new Pen(await page.context().newCDPSession(page), page), page));
});

test.describe('touch', () => {
  test.use({ hasTouch: true });
  test('finger: the hem of the skirt is pulled open to a quarter of a circle, undone in one step, and a double tap closes it', async ({ page }) => {
    await scenario(page, async () => fingerDevice(await page.context().newCDPSession(page), page));
  });
});

test('the waist is opened and gathered: wavy, with "arricciare da … a … mm", and the switch Arriccia undone in one step', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&esempio=gonna');
  await openTable(page);
  const waist = await edgeOf(page, 0, 'waist');
  await selectEdge(page, 0, waist.curve);
  // The switch is for an edge that is opened.
  await expect(page.getByTestId('gather-switch')).toHaveCount(0);
  const device = mouseDevice(page);
  let steps = 0;
  for (const end of ['last', 'first'] as const) {
    steps = await pull(page, device, 0, waist.curve, end, async () => (await spreadOf(page, 0, waist.curve)) >= 1.3, 80);
    if ((await spreadOf(page, 0, waist.curve)) >= 1.3) break;
    await page.getByTestId('undo').click();
    await frames(page, 3);
  }
  expect(steps).toBeGreaterThan(0);
  expect(await spreadOf(page, 0, waist.curve)).toBeGreaterThanOrEqual(1.3);
  await expect(page.getByTestId('gather-switch')).toHaveAttribute('aria-checked', 'false');
  await expect(page.getByTestId('edge-readout')).not.toContainText('si arriccia');
  await page.getByTestId('gather-switch').click();
  await expect(page.getByTestId('gather-switch')).toHaveAttribute('aria-checked', 'true');
  await page.screenshot({ path: 'test-results/spread-gather.png' });
  await expect(page.getByTestId('edge-readout')).toContainText(/si arriccia da [\d,]+ a [\d,]+ cm/);
  const gathered = (await edgeOf(page, 0, 'waist')).gather;
  expect(gathered).not.toBeNull();
  expect(gathered!.fromMm).toBeGreaterThan(gathered!.toMm);
  await expect(page.locator('[data-testid^="gather-0-"]')).toHaveCount(1);
  await page.getByTestId('undo').click();
  await expect(page.getByTestId('gather-switch')).toHaveAttribute('aria-checked', 'false');
  await expect(page.locator('[data-testid^="gather-0-"]')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('an opening is kept when the size changes, and a refused one says what to do', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&esempio=gonna');
  await openTable(page);
  const hem = await edgeOf(page, 0, 'hem');
  // A quarter of a circle, written as the handle would: the core takes the ratio of the document.
  const gesture = 910_900;
  await dispatch(page, { type: 'edit', edit: { type: 'setEdgeSpread', edge: { piece: 0, curve: hem.curve }, ratio: 1.5 }, gesture });
  await dispatch(page, { type: 'endGesture', gesture });
  await expect.poll(() => spreadOf(page, 0, hem.curve)).toBeCloseTo(1.5, 6);
  const size = async (n: number) => {
    await dispatch(page, { type: 'applySize', size: n, gesture: gestureIds++ });
    await frames(page, 4);
    await page.waitForFunction(
      () => ((window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern?.pieces ?? []).every((q) => !q.stale && q.outline.count >= 3),
      null,
      { timeout: 30_000 },
    );
  };
  await size(38);
  await expect.poll(() => spreadOf(page, 0, hem.curve)).toBeCloseTo(1.5, 6);
  await size(44);
  await expect.poll(() => spreadOf(page, 0, hem.curve)).toBeCloseTo(1.5, 6);
  expect((await pattern(page)).pieces.every((p) => p.refused === null)).toBe(true);

  expect(errors).toEqual([]);
});

test('on a bodice with darts an opening that does not fit says so, and what to do; the double tap on the handle brings it back', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&esempio=corpetto');
  await openTable(page);
  const view = await pattern(page);
  // The first free stretch (not a hem) of any piece that is refused when opened by x3.
  let found: { piece: number; curve: number } | null = null;
  for (const piece of view.pieces) {
    for (const e of piece.edges.filter((q) => q.kind === 'free' && q.centre === null)) {
      const gesture = gestureIds++;
      await dispatch(page, { type: 'edit', edit: { type: 'setEdgeSpread', edge: { piece: piece.id, curve: e.curve }, ratio: 3 }, gesture });
      await dispatch(page, { type: 'endGesture', gesture });
      await frames(page, 6);
      if ((await pattern(page)).pieces.some((p) => p.refused?.type === 'spreadRefused')) {
        found = { piece: piece.id, curve: e.curve };
        break;
      }
      await page.getByTestId('undo').click();
      await frames(page, 4);
    }
    if (found !== null) break;
  }
  expect(found, 'an opening of the bodice that is refused').not.toBeNull();
  await selectEdge(page, found!.piece, found!.curve);
  const status = page.getByTestId('pattern-status');
  // The sentence says why (M3 review C, M1): overlapping only for an outline that would cross itself.
  const refusal = (await pattern(page)).pieces.map((p) => p.refused).find((r) => r?.type === 'spreadRefused');
  const why = refusal?.type === 'spreadRefused' ? refusal.why : null;
  console.log('WHY:', why);
  if (why === 'hinge') {
    await expect(status).toContainText('questo bordo non si apre');
    await expect(status).toContainText('non ha dove girare');
  } else {
    await expect(status).toContainText('questa apertura non entra');
    await expect(status).toContainText('Richiudi un po\' il bordo');
    await expect(status).toContainText(why === 'turn' ? 'troppo larga per la lunghezza di' : 'finirebbero una sull’altra');
  }
  await expect(status).toContainText('doppio tocco sulla maniglia per tornare a ×1');
  console.log('SENTENCE:', await status.textContent());
  await page.screenshot({ path: 'test-results/spread-refused.png' });
  // The handle is where the closed edge ends are: the double tap brings the opening back to ×1 and the line goes away.
  const device = mouseDevice(page);
  const grip = await centre(page, `spread-handle-${found!.piece}-last`);
  await device.tap(grip);
  await device.tap(grip);
  await expect.poll(async () => (await pattern(page)).pieces.some((p) => p.refused !== null)).toBe(false);
  expect(errors).toEqual([]);
});

test.describe('phone', () => {
  test.use({ viewport: { width: 390, height: 844 } });
  test('the handles and the reading are inside the narrow screen', async ({ page }) => {
    const errors = await boot(page, 'e2e=1&esempio=gonna');
    await page.waitForFunction(
      () => ((window as unknown as { __mouE2E: Hook }).__mouE2E.state().pieces?.pieces ?? []).some((p) => p.status.type === 'ok'),
      null,
      { timeout: 30_000 },
    );
    await page.getByTestId('mode-pattern').click();
    await page.waitForFunction(
      () => {
        const p = (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern;
        return p !== undefined && p.pieces.length > 0 && p.pieces.every((q) => !q.stale && q.outline.count >= 3);
      },
      null,
      { timeout: 30_000 },
    );
    await frames(page, 6);
    const hem = await edgeOf(page, 0, 'hem');
    await selectEdge(page, 0, hem.curve);
    const view = page.viewportSize()!;
    for (const end of ['first', 'last']) {
      const box = (await page.getByTestId(`spread-handle-0-${end}`).boundingBox())!;
      expect(box.x, `${end} left`).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width, `${end} right`).toBeLessThanOrEqual(view.width + 0.5);
      expect(box.y).toBeGreaterThanOrEqual(0);
      expect(box.y + box.height).toBeLessThanOrEqual(view.height + 0.5);
      expect(box.width, 'a handle the finger can take').toBeGreaterThanOrEqual(40);
    }
    const gesture = 910_950;
    await dispatch(page, { type: 'edit', edit: { type: 'setEdgeSpread', edge: { piece: 0, curve: hem.curve }, ratio: 1.5 }, gesture });
    await dispatch(page, { type: 'endGesture', gesture });
    await expect.poll(() => spreadOf(page, 0, hem.curve)).toBeCloseTo(1.5, 6);
    await page.getByTestId('pattern-details-toggle').click();
    const readout = (await page.getByTestId('edge-readout').boundingBox())!;
    expect(readout.x).toBeGreaterThanOrEqual(0);
    expect(readout.x + readout.width).toBeLessThanOrEqual(view.width + 0.5);
    await expect(page.getByTestId('edge-readout')).toContainText('(×1,5)');
    await page.screenshot({ path: 'test-results/spread-phone.png' });
    expect(errors).toEqual([]);
  });
});

/** The size of the body, and the pieces flat again on the table. */
async function setSize(page: Page, n: number): Promise<void> {
  await dispatch(page, { type: 'applySize', size: n, gesture: gestureIds++ });
  await frames(page, 4);
  await page.waitForFunction(
    (size) => {
      const h = (window as unknown as { __mouE2E: Hook }).__mouE2E.state() as { pattern?: PatternView; interaction?: InteractionView };
      const p = h.pattern;
      return p !== undefined && p.pieces.length > 0 && p.pieces.every((q) => !q.stale && q.outline.count >= 3) && size > 0;
    },
    n,
    { timeout: 30_000 },
  );
  await frames(page, 4);
}

test('the skirt at half a circle reads "mezza ruota" at the sizes, and prints on a number of A4 sheets', async ({ page }) => {
  const errors = await bootGolden(page, 'gonna-ruota');
  await openTable(page);
  const hem = await edgeOf(page, 0, 'hem');
  await selectEdge(page, 0, hem.curve);
  const readout = page.getByTestId('edge-readout');
  await expect(readout).toContainText('si apre di ');
  await expect(readout).toContainText('a ventaglio di 45°');
  await expect(readout).toContainText('mezza ruota');
  console.log('READOUT 42:', await readout.textContent());
  expect((await edgeOf(page, 0, 'hem')).wheelDeg).toBeCloseTo(180, 1);
  await page.screenshot({ path: 'test-results/spread-wheel.png' });

  const sheets: Record<number, number> = {};
  for (const size of [38, 54, 44]) {
    await setSize(page, size);
    await selectEdge(page, 0, hem.curve);
    await expect(readout, `size ${size}`).toContainText('mezza ruota');
    await expect(readout, `size ${size}`).toContainText('a ventaglio di 45°');
    expect((await pattern(page)).pieces.every((p) => p.refused === null), `size ${size}: nothing refused`).toBe(true);
    console.log(`READOUT ${size}:`, await readout.textContent());
    // The print: the number of A4 sheets, as the bar says it.
    await page.getByTestId('print-open').click();
    await page.getByTestId('print-paper-a4').click();
    await expect.poll(async () => (await hook(page, (h) => h.state().pattern as PatternView)).pages?.sheets.length ?? 0, { timeout: 30_000 }).toBeGreaterThan(0);
    const n = (await pattern(page)).pages!.sheets.length;
    sheets[size] = n;
    await expect(page.getByTestId('print-sheets')).toHaveText(`Servono ${n} fogli.`);
    await page.getByTestId('print-close').click();
  }
  console.log('A4 sheets per size:', JSON.stringify(sheets));
  expect(sheets).toEqual({ 38: 14, 44: 15, 54: 17 });
  expect(errors).toEqual([]);
});
