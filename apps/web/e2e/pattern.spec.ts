import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import type { InteractionView, PatternView, PiecesView } from '../src/generated';
import { anchors, boot, bootGolden, dispatch, frames, state, type Pt } from './helpers';

test('the Cartamodello mode splits the view and shows an empty table with a hint', async ({ page }) => {
  const errors = await boot(page);
  await expect(page.getByTestId('pattern-table')).toHaveCount(0);
  await page.getByTestId('mode-pattern').click();
  await expect(page.getByTestId('mode-pattern')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('pattern-table')).toBeVisible();
  await expect(page.getByTestId('pattern-hint')).toContainText('Crea un pezzo in Pezzi');
  await expect(page.getByTestId('pattern-ruler')).toBeVisible();
  await expect(page.getByTestId('viewport-canvas')).toBeVisible();

  // The divider moves the border between body and table.
  const before = (await page.getByTestId('pattern-table').boundingBox())!;
  const handle = (await page.getByTestId('split-divider').boundingBox())!;
  const x = handle.x + handle.width / 2;
  const y = handle.y + handle.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x - 150, y, { steps: 5 });
  await page.mouse.up();
  const after = (await page.getByTestId('pattern-table').boundingBox())!;
  expect(Math.abs(after.width - before.width)).toBeGreaterThan(100);

  // Wheel zoom changes the ruler; "Inquadra" brings it back.
  const label = page.locator('.pt-ruler-label');
  const first = await label.textContent();
  await page.mouse.move(after.x + 100, after.y + 100);
  for (let i = 0; i < 6; i++) await page.mouse.wheel(0, -200);
  await expect(label).not.toHaveText(first ?? '');
  await page.getByTestId('pattern-fit').click();
  await expect(label).toHaveText(first ?? '');

  await page.getByTestId('mode-body').click();
  await expect(page.getByTestId('pattern-table')).toHaveCount(0);
  expect(errors).toEqual([]);
});

interface Hook {
  state(): { pattern?: PatternView; pieces?: PiecesView; interaction?: InteractionView };
  patternGeometry(): Float32Array;
}

const table = (page: Page) =>
  page.evaluate(() => {
    const hook = (window as unknown as { __mouE2E: Hook }).__mouE2E;
    return { pattern: hook.state().pattern ?? null, geometry: Array.from(hook.patternGeometry()) };
  });

const pieceCount = (page: Page) =>
  page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pieces?.pieces.length ?? 0);

async function stroke(page: Page, a: Pt, b: Pt): Promise<void> {
  await page.mouse.move(a.x, a.y);
  await frames(page);
  await page.mouse.down();
  for (let i = 1; i <= 12; i++) {
    await page.mouse.move(a.x + ((b.x - a.x) * i) / 12, a.y + ((b.y - a.y) * i) / 12);
    await frames(page, 1);
  }
  await page.mouse.up();
  await frames(page);
}

/** Moves the line or the node at `a`: a drag moves only what a tap selected. */
async function pull(page: Page, a: Pt, b: Pt): Promise<void> {
  await page.mouse.click(a.x, a.y);
  await frames(page);
  await stroke(page, a, b);
}

/** A point near `from` where the hovering mouse is over `what` (`curve` or `node`), away from `avoid`. */
async function hoverFind(page: Page, from: Pt, to: Pt, what: string, avoid: Pt[]): Promise<Pt> {
  for (const t of [0.5, 0.4, 0.6, 0]) {
    for (const off of [0, 4, -4, 8, -8, 12, -12, 16, -16, 20, -20, 25, -25, 30, -30, 40, -40]) {
      const p = { x: from.x + (to.x - from.x) * t + off, y: from.y + (to.y - from.y) * t };
      await page.mouse.move(p.x, p.y);
      await frames(page);
      if ((await state(page)).interaction.hover === what && avoid.every((n) => Math.hypot(p.x - n.x, p.y - n.y) > 15)) return p;
    }
  }
  throw new Error(`no ${what} under the mouse near ${JSON.stringify(from)}`);
}

/** A point within 48 px of `around` where the hovering mouse is over a node: rings outwards. */
async function hoverNode(page: Page, around: Pt): Promise<Pt> {
  for (let r = 0; r <= 48; r += 6) {
    const steps = Math.max(1, Math.round((2 * Math.PI * r) / 6));
    for (let i = 0; i < steps; i++) {
      const p = { x: around.x + r * Math.cos((2 * Math.PI * i) / steps), y: around.y + r * Math.sin((2 * Math.PI * i) / steps) };
      await page.mouse.move(p.x, p.y);
      await frames(page, 2);
      if ((await state(page)).interaction.hover === 'node') return p;
    }
  }
  throw new Error(`no node under the mouse near ${JSON.stringify(around)}`);
}

test('a traced zone lies flat on the table, and follows a node dragged beside it', async ({ page }) => {
  const errors = await boot(page);
  await page.getByTestId('mode-lines').click();
  await expect.poll(async () => (await state(page)).interaction.mode).toBe('lines');
  // A loop round the front of the chest, as in pieces.spec.ts: a line from the neck to the
  // waist, bent out to the shoulder, the side of the bust and below it, its end joined to its start.
  const a = await anchors(page);
  const neck = a.neckFront!;
  const waist = a.waistFront!;
  const shoulder = { x: (a.neckSideL!.x + a.shoulderL!.x) / 2, y: (a.neckSideL!.y + a.shoulderL!.y) / 2 };
  const side = { x: a.bustApexL!.x + 25, y: a.bustApexL!.y + 25 };
  const low = { x: waist.x + 8, y: waist.y - 25 };
  await stroke(page, neck, waist);
  await expect.poll(async () => (await state(page)).lines.curves.length).toBe(1);
  let nodes = 3;
  for (const [from, to] of [
    [neck, shoulder],
    [shoulder, side],
    [side, low],
  ] as const) {
    const grab = await hoverFind(page, from, waist, 'curve', [from, waist]);
    await pull(page, grab, to);
    await expect.poll(async () => (await state(page)).lines.curves[0]?.nodeCount).toBe(nodes);
    nodes += 1;
  }
  await pull(page, waist, neck);
  await expect.poll(async () => (await state(page)).lines.curves[0]?.closed, { timeout: 5000 }).toBe(true);

  // A piece inside it.
  await page.getByTestId('mode-pieces').click();
  await frames(page, 4);
  const b = await anchors(page);
  const k = (b.waistFront!.y - b.neckFront!.y) / (waist.y - neck.y);
  const corners: Pt[] = [
    b.neckFront!,
    { x: (b.neckSideL!.x + b.shoulderL!.x) / 2, y: (b.neckSideL!.y + b.shoulderL!.y) / 2 },
    { x: b.bustApexL!.x + 25 * k, y: b.bustApexL!.y + 25 * k },
    { x: b.waistFront!.x + 8 * k, y: b.waistFront!.y - 25 * k },
  ];
  const inside = { x: corners.reduce((s, c) => s + c.x, 0) / 4, y: corners.reduce((s, c) => s + c.y, 0) / 4 };
  await page.mouse.move(inside.x, inside.y);
  await expect.poll(async () => (await state(page)).interaction.hover, { timeout: 5000 }).toBe('region');
  await page.mouse.down();
  await page.mouse.up();
  await expect.poll(() => pieceCount(page), { timeout: 5000 }).toBe(1);

  // The table: the piece with a closed outline, in its geometry.
  await page.getByTestId('mode-pattern').click();
  await expect.poll(async () => (await table(page)).pattern?.pieces[0]?.stale, { timeout: 10_000 }).toBe(false);
  const first = await table(page);
  const piece = first.pattern!.pieces[0]!;
  expect(piece.outline.count).toBeGreaterThanOrEqual(3);
  expect(first.geometry.length).toBeGreaterThanOrEqual(2 * (piece.outline.offset + piece.outline.count));
  expect(piece.edges.length).toBeGreaterThan(0);
  // Nothing to sew it to; with the mirror on (a new project), its edge down the centre is on
  // the fold (M3-T16).
  expect(piece.edges.every((e) => e.kind === 'free' || e.kind === 'fold')).toBe(true);
  expect(piece.edges.some((e) => e.kind === 'fold')).toBe(true);
  expect(first.pattern!.tableMm[0]).toBeGreaterThan(50);
  await expect(page.getByTestId('pattern-hint')).toHaveCount(0);
  await expect(page.locator('[data-testid^="table-piece-"]').first()).toBeVisible();

  // Beside the table, the node at the side of the bust dragged outwards: the outline follows.
  const c = await anchors(page);
  const kk = (c.waistFront!.y - c.neckFront!.y) / (waist.y - neck.y);
  const bust = { x: c.bustApexL!.x + 25 * kk, y: c.bustApexL!.y + 25 * kk };
  const node = await hoverNode(page, bust);
  await page.mouse.down();
  for (let i = 1; i <= 8; i++) {
    await page.mouse.move(node.x + 3 * i, node.y);
    await frames(page, 1);
  }
  await page.mouse.up();
  await frames(page, 4);
  await expect.poll(async () => (await table(page)).pattern?.revision, { timeout: 10_000 }).not.toBe(first.pattern!.revision);
  await expect.poll(async () => (await table(page)).pattern?.pieces[0]?.stale, { timeout: 10_000 }).toBe(false);
  const moved = await table(page);
  expect(moved.geometry).not.toEqual(first.geometry);
  expect(moved.pattern!.pieces[0]!.outline.count).toBeGreaterThanOrEqual(3);
  expect(errors).toEqual([]);
});

// ---- the edges of the table, on the skirt ----------------------------------------------------

/** The garment of the examples, flat on the table in Cartamodello, none of its pieces stale. */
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

/** The screen point at half the length of the edge `index` of `piece`, and the unit normals either side of it. */
async function edgeMid(page: Page, piece: number, index: number): Promise<{ x: number; y: number; n: Pt }> {
  const mat = (await page.locator('.pt-mat').boundingBox())!;
  const { pattern, geometry } = await table(page);
  const view = pattern!.pieces.find((p) => p.id === piece)!;
  const edge = view.edges[index]!;
  const k = mat.width / pattern!.tableMm[0];
  const pts: Pt[] = [];
  for (let i = edge.span.offset; i < edge.span.offset + edge.span.count; i++) pts.push({ x: geometry[2 * i]!, y: geometry[2 * i + 1]! });
  let rest = edge.lenMm / 2;
  for (let i = 1; i < pts.length; i++) {
    const a = pts[i - 1]!;
    const b = pts[i]!;
    const seg = Math.hypot(b.x - a.x, b.y - a.y);
    if (rest <= seg || i === pts.length - 1) {
      const t = Math.min(1, rest / seg);
      return {
        x: mat.x + (view.atMm[0] + a.x + t * (b.x - a.x)) * k,
        y: mat.y + (view.atMm[1] + a.y + t * (b.y - a.y)) * k,
        n: { x: -(b.y - a.y) / seg, y: (b.x - a.x) / seg },
      };
    }
    rest -= seg;
  }
  throw new Error('empty edge');
}

/** The cut line of `piece` on the table, mm: its points placed by `atMm`. */
async function cutOf(page: Page, piece: number): Promise<number[]> {
  const { pattern, geometry } = await table(page);
  const view = pattern!.pieces.find((p) => p.id === piece)!;
  const out: number[] = [];
  for (let i = view.cutLine.offset; i < view.cutLine.offset + view.cutLine.count; i++) {
    out.push(view.atMm[0] + geometry[2 * i]!, view.atMm[1] + geometry[2 * i + 1]!);
  }
  return out;
}

const allowance = async (page: Page, piece: number, index: number): Promise<number | undefined> =>
  (await table(page)).pattern?.pieces.find((p) => p.id === piece)?.edges[index]?.allowanceMm;
const dropOf = async (page: Page, piece: number, index: number): Promise<number | undefined> =>
  (await table(page)).pattern?.pieces.find((p) => p.id === piece)?.edges[index]?.dropMm;

test('on the skirt a tap selects an edge, and its margin is dragged from 10 to 15 mm and undone', async ({ page }) => {
  const errors = await bootGolden(page, 'gonna-piega');
  await openTable(page);
  const side = 2; // the seam of the front (curve 4)
  const mid = await edgeMid(page, 0, side);

  // A tap on the line selects the edge and writes its length and margin in the row over the table.
  await page.mouse.click(mid.x, mid.y);
  await expect.poll(async () => (await state(page)).interaction.selection).toMatchObject({ type: 'edge', piece: 0, curve: 4 });
  await expect(page.getByTestId('edge-readout')).toContainText('margine 10 mm');
  await expect(page.getByTestId('edge-readout')).toContainText('mm');
  expect(await allowance(page, 0, side)).toBe(10);

  // Which side of the line is the band: the one where a press lands on a margin.
  let grab: Pt | null = null;
  for (const sign of [1, -1]) {
    const p = { x: mid.x + sign * mid.n.x * 8, y: mid.y + sign * mid.n.y * 8 };
    const hit = await page.evaluate(([x, y]) => (document.elementFromPoint(x!, y!) as Element | null)?.getAttribute('data-hit'), [p.x, p.y]);
    if (hit === 'margin') {
      grab = p;
      mid.n = { x: sign * mid.n.x, y: sign * mid.n.y };
      break;
    }
  }
  expect(grab, 'a margin band beside the line').not.toBeNull();

  const cutBefore = await cutOf(page, 0);
  await page.mouse.move(grab!.x, grab!.y);
  await page.mouse.down();
  let at = grab!;
  let seen = false;
  for (let i = 0; i < 40 && !seen; i++) {
    at = { x: at.x + mid.n.x, y: at.y + mid.n.y };
    await page.mouse.move(at.x, at.y);
    await frames(page, 2);
    seen = (await allowance(page, 0, side)) === 15;
  }
  expect(seen, 'the margin reaches 15 mm').toBe(true);
  await expect(page.getByTestId('drag-readout')).toHaveText('15 mm');
  await page.mouse.up();
  await frames(page, 3);
  await expect(page.getByTestId('drag-readout')).toHaveCount(0);
  expect(await allowance(page, 0, side)).toBe(15);
  await expect(page.getByTestId('edge-readout')).toContainText('margine 15 mm');
  // The cut line of the front follows the margin (M2-T25).
  expect(await cutOf(page, 0)).not.toEqual(cutBefore);

  // One step of Annulla for the whole drag.
  await page.getByTestId('undo').click();
  await expect.poll(() => allowance(page, 0, side)).toBe(10);
  expect(errors).toEqual([]);
});

test('on the skirt the hem is dragged down in steps of 5 mm from +400 to +440 mm, with the value beside the finger', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&esempio=gonna');
  await openTable(page);
  const hem = 1; // the hem of the front (curve 1)
  const handle = (await page.getByTestId('hem-handle-0').boundingBox())!;
  const from = { x: handle.x + handle.width / 2, y: handle.y + handle.height / 2 };
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  let y = from.y;
  let seen = false;
  for (let i = 0; i < 120 && !seen; i++) {
    y += 1;
    await page.mouse.move(from.x, y);
    await frames(page, 2);
    seen = (await dropOf(page, 0, hem)) === 440;
  }
  expect(seen, 'the drop reaches 440 mm').toBe(true);
  await expect(page.getByTestId('drag-readout')).toHaveText('orlo +440 mm');
  await page.mouse.up();
  await frames(page, 3);
  expect(await dropOf(page, 0, hem)).toBe(440);
  await expect.poll(async () => (await state(page)).interaction.selection).toMatchObject({ type: 'edge', piece: 0, curve: 1 });
  await expect(page.getByTestId('edge-readout')).toContainText('allungato di 440 mm');
  await page.getByTestId('undo').click();
  await expect.poll(() => dropOf(page, 0, hem)).toBe(400);
  expect(errors).toEqual([]);
});

test('on the skirt "Tagliare 2, uno in specchio" changes the copies, and a drag on the bare table or a piece still pans', async ({ page }) => {
  // The half skirt of the golden garments, Specchio off: the pieces are cut twice, one mirrored (the examples of the
  // menu are the garments traced for the mirror, where the front is on the fold).
  const errors = await boot(page, 'e2e=1');
  const json = readFileSync(new URL('../../../tests/golden/gonna/project.json', import.meta.url), 'utf8');
  await dispatch(page, { type: 'loadDocument', json });
  await openTable(page);
  const copies = async () => (await table(page)).pattern?.pieces.map((p) => p.copies);
  // The reference garments are half garments: every piece is cut twice, one mirrored.
  expect(await copies()).toEqual(['mirroredPair', 'mirroredPair']);
  await expect(page.getByTestId('copies-switch')).toHaveCount(0);

  // A tap inside the front selects it; the switch appears in the row over the table.
  const front = (await page.getByTestId('table-piece-0').locator('.pt-fill').boundingBox())!;
  await page.mouse.click(front.x + front.width * 0.4, front.y + front.height * 0.6);
  await expect.poll(async () => (await state(page)).interaction.selection).toMatchObject({ type: 'piece', id: 0 });
  await expect(page.getByTestId('copies-switch')).toHaveAttribute('aria-checked', 'true');
  await page.getByTestId('copies-switch').click();
  await expect.poll(copies).toEqual(['one', 'mirroredPair']);
  await expect(page.getByTestId('table-name-0')).not.toContainText('× 2');
  await expect(page.getByTestId('table-name-1')).toContainText('× 2');
  await expect(page.getByTestId('copies-switch')).toHaveAttribute('aria-checked', 'false');

  // Pan: a drag from the middle of the piece moves the table and selects nothing new.
  const mat0 = (await page.locator('.pt-mat').boundingBox())!;
  const from = { x: front.x + front.width * 0.4, y: front.y + front.height * 0.6 };
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + 60, from.y + 30, { steps: 6 });
  await page.mouse.up();
  const mat1 = (await page.locator('.pt-mat').boundingBox())!;
  expect(Math.round(mat1.x - mat0.x)).toBe(60);
  expect(Math.round(mat1.y - mat0.y)).toBe(30);
  expect(await copies()).toEqual(['one', 'mirroredPair']);
  expect(errors).toEqual([]);
});

// ---- the finished table of the reference garments, core for real (M2-T25) --------------------

for (const [garment, letters] of [
  ['gonna', 3],
  ['corpetto', 8],
] as const) {
  test(`?esempio=${garment} on the table has its letters, notches and cut lines, all on the table`, async ({ page }) => {
    const errors = await boot(page, `e2e=1&esempio=${garment}`);
    await openTable(page);
    const { pattern, geometry } = await table(page);
    expect(pattern!.seams.length, 'letters').toBe(letters);
    expect(pattern!.seams.map((s) => s.label)).toEqual([...Array(letters).keys()]);
    expect(pattern!.seams.every((s) => s.diffMm === null)).toBe(true);
    const [w, h] = pattern!.tableMm;
    for (const p of pattern!.pieces) {
      expect(p.cutLine.count).toBeGreaterThanOrEqual(4);
      expect(p.notches.count).toBeGreaterThan(0);
      expect(p.notches.count % 2).toBe(0);
      expect(p.refused).toBeNull();
      expect(p.edges.some((e) => e.hem)).toBe(true);
      for (let i = p.cutLine.offset; i < p.cutLine.offset + p.cutLine.count; i++) {
        const x = p.atMm[0] + geometry[2 * i]!;
        const y = p.atMm[1] + geometry[2 * i + 1]!;
        expect(x >= -0.01 && y >= -0.01 && x <= w + 0.01 && y <= h + 0.01, 'the cut line on the table').toBe(true);
      }
      await expect(page.getByTestId(`cut-${p.id}`)).toHaveCount(1);
    }
    expect(errors).toEqual([]);
  });
}

test('on the skirt the hem lengthened by 400 mm more grows the side the same on both pieces, and is undone', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&esempio=gonna');
  await openTable(page);
  const before = await table(page);
  const sideOf = (pattern: PatternView): number[] => {
    const seam = pattern.seams.find((s) => s.kind === 'join')!;
    return seam.sides.map((side) => pattern.pieces.find((p) => p.id === side.piece)!.edges[side.edge]!.lenMm);
  };
  const side0 = sideOf(before.pattern!);
  // The middle of the hem of the back on the table, mm.
  const back = before.pattern!.pieces[1]!;
  const hem = back.edges.find((e) => e.hem)!;
  const mid = hem.span.offset + Math.floor((hem.span.count - 1) / 2);
  const at: [number, number] = [back.atMm[0] + before.geometry[2 * mid]!, back.atMm[1] + before.geometry[2 * mid + 1]!];
  const target = { type: 'edge', piece: back.id, curve: hem.curve };
  const gesture = 900_400;
  await dispatch(page, { type: 'patternPointer', phase: 'down', gesture, atMm: at, target });
  for (let k = 1; k <= 8; k++) {
    await dispatch(page, { type: 'patternPointer', phase: 'move', gesture, atMm: [at[0], at[1] + 50 * k + 1], target });
    await frames(page, 1);
  }
  await dispatch(page, { type: 'patternPointer', phase: 'up', gesture, atMm: [at[0], at[1] + 401], target });
  await expect.poll(async () => (await table(page)).pattern?.pieces[1]?.edges.find((e) => e.hem)?.dropMm).toBe(800);
  const after = sideOf((await table(page)).pattern!);
  for (const [k, len] of after.entries()) expect(Math.abs(len - side0[k]! - 400)).toBeLessThan(0.01);
  await page.getByTestId('undo').click();
  await expect.poll(async () => sideOf((await table(page)).pattern!)).toEqual(side0);
  expect(errors).toEqual([]);
});
