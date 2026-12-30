import { expect, test, type Page } from '@playwright/test';
import { CENTRE_BACK } from '../src/generated/constants';
import type { InteractionView, PatternView } from '../src/generated';
import { CENTRE_FRONT } from '../src/generated';
import { anchors, anchorsOff, bootGolden, dispatch, frames, state, type Pt, unfold } from './helpers';

/**
 * The fly of the trousers (M8, `docs/plans/M8-patta.md`, T5) with the core for real: "Cerniera" at the centre front
 * makes it, with its two pieces and the line of its topstitching. The example is in `examplesReady.spec.ts`.
 */

interface Hook {
  state(): { pattern?: PatternView; interaction: InteractionView };
}

const pattern = (page: Page) => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern!);
const zips = async (page: Page) => ((await pattern(page)).closures ?? []).map((c) => `${c.kind} ${c.labelCm}`);
const extras = async (page: Page) => ((await pattern(page)).extras ?? []).map((e) => e.kind).sort();
const PIECES = ['flyFacing', 'flyShield'];

/** A point of the edge along `curve`, on the path itself. */
const onEdge = (page: Page, curve: number, piece: number): Promise<Pt> =>
  page.evaluate(([curve, piece]) => {
    const el = document.querySelector(`[data-piece-id="${piece}"] [data-hit="edge"][data-curve="${curve}"]`) as SVGPathElement;
    const p = el.getPointAtLength(el.getTotalLength() * 0.6).matrixTransform(el.getScreenCTM()!);
    return { x: p.x, y: p.y };
  }, [curve, piece] as const);

/** On the table, with the centre front of `piece` selected. */
async function openFront(page: Page, garment: string, piece = 0): Promise<string[]> {
  const errors = await bootGolden(page, garment);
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
  const at = await onEdge(page, CENTRE_FRONT, piece);
  await page.mouse.click(at.x, at.y);
  return errors;
}

async function onTheTable(page: Page, name: string): Promise<void> {
  const errors = await openFront(page, 'pantaloni');
  const zip = page.getByTestId('zip-switch');
  const fly = page.getByTestId('fly-switch');
  const line = page.locator('.pt-fly');
  await expect(zip).toHaveAttribute('aria-checked', 'false');
  await expect(fly).toHaveCount(0);

  // One tap: the zip, the two pieces and the line, all in the first update that has the zip.
  await page.evaluate(() => {
    const w = window as unknown as { __mouE2E: Hook; __first?: string[] };
    const look = () => {
      const p = w.__mouE2E.state().pattern;
      if ((p?.closures ?? []).length === 0) return requestAnimationFrame(look);
      w.__first = [...(p!.extras ?? []).map((e) => e.kind).sort(), `line ${(p!.flies ?? []).some((f) => f.stitch.count > 2)}`];
    };
    look();
  });
  await zip.click();
  await expect.poll(() => zips(page)).toEqual(['fly 16']);
  expect(await page.waitForFunction(() => (window as unknown as { __first?: string[] }).__first).then((h) => h.jsonValue())).toEqual([...PIECES, 'line true']);
  await expect(fly).toHaveAttribute('aria-checked', 'true');
  await expect(zip).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByTestId('zip-length')).toHaveText('16 cm');
  await expect(line).toHaveCount(1);
  await frames(page, 6);
  await page.screenshot({ path: `test-results/fly-${name}.png` });

  // Off: the zip stays, and the switch with it; on again, the pieces are back.
  await fly.click();
  await expect.poll(() => zips(page)).toEqual(['zip 16']);
  await expect.poll(() => extras(page)).toEqual([]);
  await expect(line).toHaveCount(0);
  await expect(fly).toHaveAttribute('aria-checked', 'false');
  await fly.click();
  await expect.poll(() => extras(page)).toEqual(PIECES);
  await expect(line).toHaveCount(1);

  // One Annulla for each tap; the first takes all away.
  for (const left of [['zip 16'], ['fly 16'], []]) {
    await page.getByTestId('undo').click();
    await expect.poll(() => zips(page)).toEqual(left);
  }
  await expect.poll(() => extras(page)).toEqual([]);
  await expect(line).toHaveCount(0);
  await expect(fly).toHaveCount(0);

  // The switch of the zip takes the fly away with it.
  await page.getByTestId('redo').click();
  await expect.poll(() => zips(page)).toEqual(['fly 16']);
  await zip.click();
  await expect.poll(() => zips(page)).toEqual([]);
  await expect(fly).toHaveCount(0);
  expect(errors).toEqual([]);
}

test.describe('on a desktop', () => {
  test.use({ viewport: { width: 1440, height: 900 } });
  test('the switch beside the zip', async ({ page }) => onTheTable(page, 'desktop'));

  test('a tap on the facing or on the shield selects the centre front', async ({ page }) => {
    const errors = await openFront(page, 'pantaloni');
    await page.getByTestId('zip-switch').click();
    await expect.poll(() => extras(page)).toEqual(PIECES);
    for (const kind of PIECES) {
      await page.keyboard.press('Escape');
      await expect(page.getByTestId('fly-switch')).toHaveCount(0);
      const b = (await page.locator(`[data-testid^="table-extra-${kind}"]`).boundingBox())!;
      await page.mouse.click(b.x + b.width / 2, b.y + b.height / 2);
      await expect(page.getByTestId('fly-switch')).toHaveAttribute('aria-checked', 'true');
      expect((await state(page)).interaction.closure?.curve).toBe(CENTRE_FRONT);
    }
    expect(errors).toEqual([]);
  });

  test('the slider goes from 10 to 20 cm and the pieces follow', async ({ page }) => {
    const errors = await openFront(page, 'pantaloni');
    await page.getByTestId('zip-switch').click();
    await expect.poll(() => zips(page)).toEqual(['fly 16']);
    const shield = async () => (await pattern(page)).extras!.find((e) => e.kind === 'flyShield')!.lenMm;
    const slider = page.locator('[data-hit="zip"]').first();
    for (const [by, cm] of [[-400, 10], [500, 20]] as const) {
      await frames(page, 4);
      const b = (await slider.boundingBox())!;
      const at = { x: b.x + b.width / 2, y: b.y + b.height / 2 };
      await page.mouse.move(at.x, at.y);
      await page.mouse.down();
      await page.mouse.move(at.x, at.y + by, { steps: 10 });
      await frames(page, 2);
      await page.mouse.up();
      await expect.poll(() => zips(page)).toEqual([`fly ${cm}`]);
      await expect.poll(shield).toBeCloseTo(cm * 10 + 35, 0);
      expect(await extras(page)).toEqual(PIECES);
    }
    expect(errors).toEqual([]);
  });

  test('a jumpsuit keeps the plain zip and says why', async ({ page }) => {
    // Its bodice is on the fold there: the seam is that of the trousers.
    const errors = await openFront(page, 'tuta', 2);
    // A zip in front alone would shut the wearer out: first one down the centre back.
    await dispatch(page, { type: 'setZip', curve: CENTRE_BACK, on: true, gesture: 9001 });
    await dispatch(page, { type: 'endGesture', gesture: 9001 });
    await unfold(page, 'zip-switch');
    await expect(page.getByTestId('zip-switch')).toBeEnabled();
    await page.getByTestId('zip-switch').click();
    await expect(page.getByTestId('zip-switch')).toHaveAttribute('aria-checked', 'true');
    await expect(page.getByTestId('zip-help')).toContainText('La patta parte dalla vita');
    expect(await extras(page)).toEqual([]);
    await expect(page.locator('.pt-fly')).toHaveCount(0);
    await page.screenshot({ path: 'test-results/fly-jumpsuit.png' });
    expect(errors).toEqual([]);
  });

  test('the pieces, the letter and the line on the sheets of the preview', async ({ page }) => {
    const errors = await openFront(page, 'pantaloni-patta');
    await dispatch(page, { type: 'previewPrint', paper: 'a4' });
    await expect.poll(async () => (await pattern(page)).pages?.sheets.length ?? 0, { timeout: 20_000 }).toBeGreaterThan(0);
    expect(await extras(page)).toEqual([...PIECES, 'waistband']);
    for (const kind of PIECES) await expect(page.locator(`[data-testid^="table-extra-${kind}"]`)).toBeVisible();
    await expect(page.locator('.pt-fly')).toHaveCount(1);
    const label = (await pattern(page)).flies![0]!.label;
    await expect(page.locator('svg text').filter({ hasText: new RegExp(`^${String.fromCharCode(65 + label)}$`) }).first()).toBeVisible();
    await page.screenshot({ path: 'test-results/fly-sheets.png' });
    expect(errors).toEqual([]);
  });

  test('the switch in Linee, on the centre selected on the body', async ({ page }) => {
    const errors = await bootGolden(page, 'pantaloni');
    await page.getByTestId('mode-lines').click();
    await expect.poll(async () => (await state(page)).interaction.mode).toBe('lines');
    await dispatch(page, { type: 'cameraView', view: 'front' });
    await page.waitForTimeout(600);
    const a = await anchors(page);
    await anchorsOff(page);
    const [waist, crotch] = [a.waistFront!, a.crotch!];
    await page.mouse.click(waist.x, waist.y + (crotch.y - waist.y) * 0.6);
    await expect(page.getByTestId('ctx-centre')).toBeVisible();
    await expect(page.getByTestId('zip-help')).toContainText('la patta, nasconde la cerniera', { timeout: 10_000 });
    await page.getByTestId('zip-switch').click();
    await expect(page.getByTestId('fly-switch')).toHaveAttribute('aria-checked', 'true');
    await page.getByTestId('fly-switch').click();
    await expect(page.getByTestId('fly-switch')).toHaveAttribute('aria-checked', 'false');
    await expect(page.getByTestId('zip-switch')).toHaveAttribute('aria-checked', 'true');
    expect(errors).toEqual([]);
  });
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });
  test('the switch beside the zip', async ({ page }) => onTheTable(page, 'phone'));
});
