import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { expect, type CDPSession, type Page } from '@playwright/test';
import type { UiUpdate } from '../src/generated';

/** The subset of the core state the e2e tests read (from the generated `UiUpdate`). */
export type E2eState = Required<Pick<UiUpdate, 'lines' | 'interaction' | 'anchors' | 'history'>>;

export interface Pt {
  x: number;
  y: number;
}

/**
 * Boots the app with the e2e hook, fails the test on any console error, and returns the error list. An example in
 * the address is only a setup here, so it opens with "Addosso" off (`addosso=no`); say `addosso=si` to keep it.
 */
export async function boot(page: Page, query = 'e2e=1'): Promise<string[]> {
  const errors: string[] = [];
  page.on('console', (m) => {
    if (m.type() === 'error') errors.push(m.text());
  });
  page.on('pageerror', (e) => errors.push(String(e)));
  const still = /(^|&)(esempio|example)=/.test(query) && !query.includes('addosso=');
  await page.goto(`/?${query}${still ? '&addosso=no' : ''}`);
  await page.waitForFunction(() => document.documentElement.dataset.mouStatus !== 'loading', null, { timeout: 10_000 });
  expect(await page.evaluate(() => document.documentElement.dataset.mouStatus), 'app status').toBe('ready');
  await page.waitForFunction(() => (window as unknown as { __mouE2E?: { state(): unknown } }).__mouE2E?.state() != null);
  return errors;
}

/**
 * Boots with a garment of `tests/golden/` as it is, opened like an example: for the garments whose example in the
 * menu already has a zip and a waistband (M8-T19).
 */
export async function bootGolden(page: Page, name: string): Promise<string[]> {
  const errors = await boot(page, 'e2e=1&ripresa=no');
  const json = readFileSync(fileURLToPath(new URL(`../../../tests/golden/${name}/project.json`, import.meta.url)), 'utf8');
  await dispatch(page, { type: 'openExample', json });
  await expect.poll(async () => (await state(page)).lines.curves.length).toBeGreaterThan(0);
  return errors;
}

export const state = (page: Page): Promise<E2eState> =>
  page.evaluate(() => (window as unknown as { __mouE2E: { state(): unknown } }).__mouE2E.state() as never);

export const dispatch = (page: Page, cmd: object): Promise<void> =>
  page.evaluate((c) => (window as unknown as { __mouE2E: { dispatch(c: object): void } }).__mouE2E.dispatch(c), cmd);

/** Lets the core process what was sent: a few animation frames. */
export const frames = (page: Page, n = 3): Promise<void> =>
  page.evaluate(
    (count) =>
      new Promise<void>((resolve) => {
        const step = (left: number) => (left <= 0 ? resolve() : requestAnimationFrame(() => step(left - 1)));
        step(count);
      }),
    n,
  );

export async function canvasBox(page: Page): Promise<{ x: number; y: number; width: number; height: number }> {
  return (await page.getByTestId('viewport-canvas').boundingBox())!;
}

export async function canvasCenter(page: Page): Promise<Pt> {
  const b = await canvasBox(page);
  return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
}

/** Turns the anchor overlay on and returns every projected landmark in page coordinates (hidden ones too: their screen position is still right). */
export async function anchors(page: Page): Promise<Record<string, Pt>> {
  await dispatch(page, { type: 'setAnchors', enabled: true });
  await expect.poll(async () => (await state(page)).anchors.points.length, { timeout: 5000 }).toBeGreaterThan(0);
  const box = await canvasBox(page);
  const out: Record<string, Pt> = {};
  for (const p of (await state(page)).anchors.points) {
    out[p.key] = { x: box.x + p.xPx, y: box.y + p.yPx };
  }
  return out;
}

export async function anchorsOff(page: Page): Promise<void> {
  await dispatch(page, { type: 'setAnchors', enabled: false });
  await expect.poll(async () => (await state(page)).anchors.enabled).toBe(false);
  await frames(page);
}

// ---- pen: real pointer events with `pointerType: "pen"`, through the DevTools protocol --------

export class Pen {
  constructor(
    private readonly cdp: CDPSession,
    private readonly page: Page,
  ) {}

  private async send(type: 'mouseMoved' | 'mousePressed' | 'mouseReleased', p: Pt, down: boolean): Promise<void> {
    await this.cdp.send('Input.dispatchMouseEvent', {
      type,
      x: p.x,
      y: p.y,
      button: type === 'mouseMoved' && !down ? 'none' : 'left',
      buttons: down && type !== 'mouseReleased' ? 1 : 0,
      clickCount: type === 'mouseMoved' ? 0 : 1,
      pointerType: 'pen',
    });
  }

  /** Hovers (pen in range, not touching) and waits until the core has processed it. */
  async hover(p: Pt): Promise<void> {
    await this.send('mouseMoved', p, false);
    await frames(this.page);
  }

  async down(p: Pt): Promise<void> {
    await this.send('mousePressed', p, true);
  }

  async move(p: Pt): Promise<void> {
    await this.send('mouseMoved', p, true);
  }

  async up(p: Pt): Promise<void> {
    await this.send('mouseReleased', p, true);
    await frames(this.page);
  }

  async tap(p: Pt): Promise<void> {
    await this.down(p);
    await this.up(p);
    await frames(this.page, 2);
  }

  /** Moves the line or the node at `a`: a drag moves only what a tap selected. */
  async pull(a: Pt, b: Pt): Promise<(string | undefined)[]> {
    await this.tap(a);
    return this.stroke(a, b);
  }

  /** A whole stroke from `a` to `b` in `steps` moves; returns the snaps seen from the start to the release. */
  async stroke(a: Pt, b: Pt, steps = 12): Promise<(string | undefined)[]> {
    await this.hover(a);
    const seen: (string | undefined)[] = [snapKey((await state(this.page)).interaction.snap)];
    await this.down(a);
    for (let i = 1; i <= steps; i++) {
      await this.move({ x: a.x + ((b.x - a.x) * i) / steps, y: a.y + ((b.y - a.y) * i) / steps });
      await frames(this.page, 1);
      seen.push(snapKey((await state(this.page)).interaction.snap));
    }
    await this.up(b);
    return seen;
  }

  /** The pen leaves the digitiser range: fingers count again (the page sees a `pointerout` to nowhere). */
  async leave(): Promise<void> {
    await this.page.evaluate(() =>
      window.dispatchEvent(new PointerEvent('pointerout', { pointerType: 'pen', relatedTarget: null, bubbles: true })),
    );
  }
}

export function snapKey(snap: E2eState['interaction']['snap']): string | undefined {
  if (snap === null) return undefined;
  return 'key' in snap ? `${snap.type}:${snap.key}` : snap.type;
}

// ---- touch: raw touch points through the DevTools protocol ----------------------------------

export async function touch(cdp: CDPSession, type: 'touchStart' | 'touchMove' | 'touchEnd', points: (Pt & { id: number })[]): Promise<void> {
  await cdp.send('Input.dispatchTouchEvent', { type, touchPoints: points });
}

// ---- pixels ---------------------------------------------------------------------------------

/**
 * Counts body pixels (darker than the light stage, whose colour is read in the corner) of the canvas: on the row `y`
 * (CSS px from the top of the canvas) or, without `y`, on the whole canvas.
 */
export async function bodyPixels(page: Page, y?: number): Promise<number> {
  const png = await page.getByTestId('viewport-canvas').screenshot();
  return page.evaluate(
    async ([b64, row]) => {
      const img = new Image();
      img.src = `data:image/png;base64,${b64}`;
      await img.decode();
      const c = document.createElement('canvas');
      c.width = img.width;
      c.height = img.height;
      const ctx = c.getContext('2d') as CanvasRenderingContext2D;
      ctx.drawImage(img, 0, 0);
      const box = document.querySelector('[data-testid="viewport-canvas"]')!.getBoundingClientRect();
      const scale = img.height / box.height;
      const y0 = row === null ? 0 : Math.round((row as number) * scale);
      const y1 = row === null ? img.height : y0 + 1;
      const stage = ctx.getImageData(3, 3, 1, 1).data;
      const d = ctx.getImageData(0, y0, img.width, y1 - y0).data;
      let n = 0;
      for (let i = 0; i < d.length; i += 4) if (Math.max(d[i]!, d[i + 1]!, d[i + 2]!) < stage[0]! - 12) n++;
      return n;
    },
    [png.toString('base64'), y ?? null] as const,
  );
}

/** The golden bodice without its four darts: the front pulls (M2 review M3). */
export function bodiceWithoutDarts(): string {
  const doc = JSON.parse(readFileSync(new URL('../../../tests/golden/corpetto/project.json', import.meta.url), 'utf8')) as {
    lines: { nodes: { id: number }[]; curves: { id: number }[] };
  };
  const darts = new Set([7, 8, 9, 10]);
  const dartNodes = new Set([59, 60, 61, 62]);
  doc.lines.curves = doc.lines.curves.filter((c) => !darts.has(c.id));
  doc.lines.nodes = doc.lines.nodes.filter((n) => !dartNodes.has(n.id));
  return JSON.stringify(doc);
}

/**
 * With the mirror on, from a new project: traces half a front with the pen and makes it a piece. One line from the
 * centre at the neck to the centre at the waist, bent out to the shoulder and to the side of the bust: it closes on the
 * centre with the middle line of the body, and a tap inside the zone makes the piece. Leaves the mode on Pezzi.
 */
export async function halfFront(page: Page): Promise<void> {
  await page.getByTestId('mode-lines').click();
  await expect.poll(async () => (await state(page)).interaction.mode).toBe('lines');
  const a = await anchors(page);
  const pen = new Pen(await page.context().newCDPSession(page), page);
  const neck = a.neckFront!;
  const waist = a.waistFront!;
  const shoulder = { x: (a.neckSideL!.x + a.shoulderL!.x) / 2, y: (a.neckSideL!.y + a.shoulderL!.y) / 2 };
  const side = { x: a.bustApexL!.x + 25, y: a.bustApexL!.y + 25 };
  const bend = async (from: Pt, to: Pt, near: Pt[]): Promise<Pt> => {
    for (const t of [0.5, 0.4, 0.6]) {
      for (const off of [0, 4, -4, 8, -8, 12, -12, 16, -16, 20, -20, 25, -25, 30, -30, 40, -40]) {
        const p = { x: from.x + (to.x - from.x) * t + off, y: from.y + (to.y - from.y) * t };
        await pen.hover(p);
        if ((await state(page)).interaction.hover === 'curve' && near.every((n) => Math.hypot(p.x - n.x, p.y - n.y) > 15)) return p;
      }
    }
    throw new Error('no point where the pen hovers the curve');
  };
  await pen.stroke(neck, waist);
  await expect.poll(async () => (await state(page)).lines.curves.length).toBe(1);
  await pen.pull(await bend(neck, waist, [neck, waist]), shoulder);
  await expect.poll(async () => (await state(page)).lines.curves[0]?.nodeCount).toBe(3);
  await pen.pull(await bend(shoulder, waist, [shoulder, waist]), side);
  await expect.poll(async () => (await state(page)).lines.curves[0]?.nodeCount).toBe(4);
  await expect.poll(async () => (await state(page)).lines.curves.every((c) => !c.stale), { timeout: 5000 }).toBe(true);

  await page.getByTestId('mode-pieces').click();
  await frames(page, 4);
  const b = await anchors(page);
  const k = (b.waistFront!.y - b.neckFront!.y) / (waist.y - neck.y); // the Pezzi panel makes the body smaller
  const corners: Pt[] = [
    b.neckFront!,
    { x: (b.neckSideL!.x + b.shoulderL!.x) / 2, y: (b.neckSideL!.y + b.shoulderL!.y) / 2 },
    { x: b.bustApexL!.x + 25 * k, y: b.bustApexL!.y + 25 * k },
    b.waistFront!,
  ];
  const inside = { x: corners.reduce((s, c) => s + c.x, 0) / 4, y: corners.reduce((s, c) => s + c.y, 0) / 4 };
  await pen.hover(inside);
  await expect.poll(async () => (await state(page)).interaction.hover, { timeout: 5000 }).toBe('region');
  await pen.down(inside);
  await pen.up(inside);
  const pieceCount = (): Promise<number> =>
    page.evaluate(() => (window as unknown as { __mouE2E: { state(): { pieces?: { pieces: unknown[] } } } }).__mouE2E.state().pieces?.pieces.length ?? 0);
  await expect.poll(pieceCount, { timeout: 5000 }).toBe(1);
  await anchorsOff(page);
}

/** Opens "More" of the edge selected, where the tool `id` is behind it, as who looks for it does. */
export async function unfold(page: Page, id: string): Promise<void> {
  const [tool, more] = [page.getByTestId(id), page.getByTestId('edge-more')];
  await expect(tool.or(more).first()).toBeVisible();
  if ((await tool.count()) === 0) await more.click();
  await expect(tool).toBeVisible();
}
