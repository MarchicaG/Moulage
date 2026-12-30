import { expect, test, type CDPSession, type Page } from '@playwright/test';
import { anchors, boot, canvasBox, canvasCenter, dispatch, frames, Pen, state, touch, type Pt } from './helpers';

/** What the scenario needs from a pointing device. All of them are real input events. */
interface Device {
  hover(p: Pt): Promise<void>;
  /** A press and release in the same place. */
  tap(p: Pt): Promise<void>;
  /** A press, a slow move and a release. */
  drag(a: Pt, b: Pt): Promise<void>;
  /** A stroke that draws a line in the Linee mode (the finger does not draw: see the touch test). */
  stroke(a: Pt, b: Pt): Promise<void>;
}

function penDevice(pen: Pen, page: Page): Device {
  return {
    hover: (p) => pen.hover(p),
    tap: async (p) => {
      await pen.hover(p);
      await pen.down(p);
      await pen.up(p);
    },
    drag: async (a, b) => {
      await pen.hover(a);
      await pen.down(a);
      for (let i = 1; i <= 10; i++) {
        await pen.move({ x: a.x + ((b.x - a.x) * i) / 10, y: a.y + ((b.y - a.y) * i) / 10 });
        await frames(page, 1);
      }
      await pen.up(b);
    },
    stroke: async (a, b) => {
      await pen.stroke(a, b);
    },
  };
}

function mouseDevice(page: Page): Device {
  const mouse = page.mouse;
  return {
    hover: async (p) => {
      await mouse.move(p.x, p.y);
      await frames(page);
    },
    tap: async (p) => {
      await mouse.move(p.x, p.y);
      await mouse.down();
      await mouse.up();
      await frames(page);
    },
    drag: async (a, b) => {
      await mouse.move(a.x, a.y);
      await mouse.down();
      for (let i = 1; i <= 10; i++) {
        await mouse.move(a.x + ((b.x - a.x) * i) / 10, a.y + ((b.y - a.y) * i) / 10);
        await frames(page, 1);
      }
      await mouse.up();
      await frames(page);
    },
    stroke: async (a, b) => {
      await mouse.move(a.x, a.y);
      await frames(page);
      await mouse.down();
      for (let i = 1; i <= 12; i++) {
        await mouse.move(a.x + ((b.x - a.x) * i) / 12, a.y + ((b.y - a.y) * i) / 12);
        await frames(page, 1);
      }
      await mouse.up();
      await frames(page);
    },
  };
}

/** A finger: it taps and drags; it cannot hover. */
function fingerDevice(cdp: CDPSession, page: Page): Device {
  return {
    hover: async () => {},
    tap: async (p) => {
      await touch(cdp, 'touchStart', [{ ...p, id: 1 }]);
      await touch(cdp, 'touchEnd', []);
      await frames(page);
    },
    drag: async (a, b) => {
      await touch(cdp, 'touchStart', [{ ...a, id: 1 }]);
      for (let i = 1; i <= 10; i++) {
        await touch(cdp, 'touchMove', [{ x: a.x + ((b.x - a.x) * i) / 10, y: a.y + ((b.y - a.y) * i) / 10, id: 1 }]);
        await frames(page, 1);
      }
      await touch(cdp, 'touchEnd', []);
      await frames(page);
    },
    stroke: async () => {
      throw new Error('a finger does not draw');
    },
  };
}

const pieces = async (page: Page) => (await page.evaluate(() => (window as unknown as { __mouE2E: { state(): { pieces?: { pieces: unknown[] } } } }).__mouE2E.state().pieces?.pieces ?? [])) as {
  id: number;
  name: string;
  status: { type: string };
  areaMm2: number;
}[];

/**
 * Draws the loop on the chest with `draw` (a pen or a mouse), goes to Pezzi and
 * runs the piece scenario with the real pointer of `device`.
 */
async function scenario(page: Page, make: () => Promise<{ draw: Device; device: Device }>, canHover: boolean) {
  const errors = await boot(page);
  const { draw, device } = await make();
  const hoverProbe = draw;
  await page.getByTestId('mode-lines').click();
  await expect.poll(async () => (await state(page)).interaction.mode).toBe('lines');
  const a = await anchors(page);
  // One line from the neck to the waist, bent out to the shoulder and to the side of the bust,
  // then its end dragged onto its start: a closed curve of four nodes round the front of the
  // chest (the end node, joined into the first, is no longer a corner of the loop).
  const neck = a.neckFront!;
  const waist = a.waistFront!;
  const shoulder = { x: (a.neckSideL!.x + a.shoulderL!.x) / 2, y: (a.neckSideL!.y + a.shoulderL!.y) / 2 };
  const side = { x: a.bustApexL!.x + 25, y: a.bustApexL!.y + 25 };
  const low = { x: waist.x + 8, y: waist.y - 25 };
  // A drag moves only what a tap selected.
  const pull = async (from: Pt, to: Pt) => {
    await draw.tap(from);
    await draw.stroke(from, to);
  };
  const bend = async (from: Pt, to: Pt, nodes: number, near: Pt[]) => {
    let grab: Pt | null = null;
    for (const t of [0.5, 0.4, 0.6]) {
      if (grab !== null) break;
      // The curve bows away from the chord: look on both sides of it.
      for (const off of [0, 4, -4, 8, -8, 12, -12, 16, -16, 20, -20, 25, -25, 30, -30, 40, -40]) {
        const p = { x: from.x + (to.x - from.x) * t + off, y: from.y + (to.y - from.y) * t };
        await hoverProbe.hover(p);
        if ((await state(page)).interaction.hover === 'curve' && near.every((n) => Math.hypot(p.x - n.x, p.y - n.y) > 15)) {
          grab = p;
          break;
        }
      }
    }
    expect(grab, 'a point where the pen hovers the curve').not.toBeNull();
    return { grab: grab!, to, nodes };
  };
  await draw.stroke(neck, waist);
  await expect.poll(async () => (await state(page)).lines.curves.length).toBe(1);
  let b1 = await bend(neck, waist, 3, [neck, waist]);
  await pull(b1.grab, shoulder);
  await expect.poll(async () => (await state(page)).lines.curves[0]?.nodeCount).toBe(3);
  b1 = await bend(shoulder, waist, 4, [shoulder, waist]);
  await pull(b1.grab, side);
  await expect.poll(async () => (await state(page)).lines.curves[0]?.nodeCount).toBe(4);
  b1 = await bend(side, waist, 5, [side, waist]);
  await pull(b1.grab, low);
  await expect.poll(async () => (await state(page)).lines.curves[0]?.nodeCount).toBe(5);
  await pull(waist, neck); // the last node joins the first: the loop is neck, shoulder, side, low
  await expect.poll(async () => (await state(page)).lines.curves[0]?.closed, { timeout: 5000 }).toBe(true);
  await expect.poll(async () => (await state(page)).lines.curves.every((c) => !c.stale), { timeout: 5000 }).toBe(true);

  await page.getByTestId('mode-pieces').click();
  await expect.poll(async () => (await state(page)).interaction.mode).toBe('pieces');
  await frames(page, 4);

  // The Pezzi panel narrows the viewport: the points are on the screen somewhere else now.
  const b = await anchors(page);
  const k = (b.waistFront!.y - b.neckFront!.y) / (waist.y - neck.y); // the body is smaller too
  const corners: Pt[] = [
    b.neckFront!,
    { x: (b.neckSideL!.x + b.shoulderL!.x) / 2, y: (b.neckSideL!.y + b.shoulderL!.y) / 2 },
    { x: b.bustApexL!.x + 25 * k, y: b.bustApexL!.y + 25 * k },
    { x: b.waistFront!.x + 8 * k, y: b.waistFront!.y - 25 * k },
  ];

  // Tap inside the loop, once the core shows the region under the pen.
  const inside: Pt = {
    x: corners.reduce((sum, c) => sum + c.x, 0) / corners.length,
    y: corners.reduce((sum, c) => sum + c.y, 0) / corners.length,
  };
  if (canHover) {
    await device.hover(inside);
    await expect.poll(async () => (await state(page)).interaction.hover, { timeout: 5000 }).toBe('region');
  }
  await device.tap(inside);
  await expect.poll(async () => (await pieces(page)).length, { timeout: 5000 }).toBe(1);

  const id = (await pieces(page))[0]!.id;
  const chip = page.getByTestId(`piece-${id}`);
  await expect(chip).toBeVisible();
  await expect.poll(async () => (await pieces(page))[0]!.status.type, { timeout: 5000 }).toBe('ok');
  await expect(page.getByTestId(`piece-${id}-area`)).toHaveText(/^\d+ cm²$/);
  expect((await pieces(page))[0]!.areaMm2).toBeGreaterThan(0);

  // Rename.
  const name = page.getByTestId(`piece-${id}-name`);
  await name.fill('Davanti');
  await name.press('Enter');
  await expect.poll(async () => (await pieces(page))[0]!.name).toBe('Davanti');

  // The chip selects the piece in the core.
  // (The new piece is already selected; touching its chip keeps it so and does nothing wrong.)
  await expect.poll(async () => (await state(page)).interaction.selection).toMatchObject({ type: 'piece', id });
  await page.getByTestId(`piece-${id}-area`).click();
  await frames(page, 3);
  expect((await state(page)).interaction.selection).toMatchObject({ type: 'piece', id });

  // Undo: the rename, then the piece.
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await pieces(page))[0]?.name).toBe('');
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await pieces(page)).length).toBe(0);

  // A tap on the head: the zone outside the triangle includes it, the core refuses.
  const head: Pt = { x: b.neckFront!.x, y: b.neckFront!.y - 0.4 * (b.waistFront!.y - b.neckFront!.y) };
  await device.tap(head);
  await expect(page.getByTestId('toast')).toContainText('la testa');
  expect(await pieces(page)).toHaveLength(0);

  // A drag orbits the view and makes no piece.
  const before = JSON.stringify((await state(page)).anchors.points);
  const from: Pt = { x: inside.x, y: inside.y };
  await device.drag(from, { x: from.x + 90, y: from.y });
  await expect.poll(async () => JSON.stringify((await state(page)).anchors.points), { timeout: 5000 }).not.toBe(before);
  expect(await pieces(page)).toHaveLength(0);
  expect(errors).toEqual([]);
}

test('mouse: a closed zone becomes a piece with the real pointer', async ({ page }) => {
  await scenario(page, async () => ({ draw: mouseDevice(page), device: mouseDevice(page) }), true);
});

test('pen: a closed zone becomes a piece with the real pointer', async ({ page }) => {
  await scenario(
    page,
    async () => {
      const d = penDevice(new Pen(await page.context().newCDPSession(page), page), page);
      return { draw: d, device: d };
    },
    true,
  );
});

test.describe('touch', () => {
  test.use({ hasTouch: true });

  // The loop is drawn with the mouse: after a pen a finger would navigate, not touch.
  test('finger: a tap makes the piece and a drag orbits', async ({ page }) => {
    await scenario(
      page,
      async () => ({ draw: mouseDevice(page), device: fingerDevice(await page.context().newCDPSession(page), page) }),
      false,
    );
  });
});

test('selectCurve selects a drawn line in the core, rejects an unknown one; a good line has no warning', async ({ page }) => {
  const errors = await boot(page);
  await page.getByTestId('mode-lines').click();
  await expect.poll(async () => (await state(page)).interaction.mode).toBe('lines');
  await dispatch(page, { type: 'setAnchors', enabled: false });
  const pen = new Pen(await page.context().newCDPSession(page), page);
  const c = await canvasCenter(page);
  await pen.stroke({ x: c.x, y: c.y - 30 }, { x: c.x, y: c.y + 30 });
  await expect.poll(async () => (await state(page)).lines.curves.length).toBe(1);
  const id = (await state(page)).lines.curves[0]!.id;
  await dispatch(page, { type: 'deselect' });
  await dispatch(page, { type: 'selectCurve', id });
  await expect.poll(async () => (await state(page)).interaction.selection).toMatchObject({ type: 'curve', id });
  await dispatch(page, { type: 'selectCurve', id: 999 });
  await frames(page, 3);
  expect((await state(page)).interaction.selection).toMatchObject({ type: 'curve', id });
  await expect(page.getByTestId('line-problem')).toHaveCount(0);
  await page.getByTestId('mode-pieces').click();
  await expect(page.getByTestId('piece-delete')).toHaveCount(0);
  expect(errors.filter((e) => !e.includes('unknownId') && !e.includes('rejected'))).toEqual([]);
});
