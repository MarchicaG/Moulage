import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test, type Page } from '@playwright/test';
import type { PatternView, PiecesView } from '../src/generated';
import { walkFirstGarment } from './firstGarmentPath';
import { anchors, boot, bodiceWithoutDarts, dispatch, frames, halfFront, Pen, touch } from './helpers';

/**
 * Screenshots to look at (`npm run screenshots`): the reference garments in Pezzi and in
 * Cartamodello, desktop and phone. Not a check: the pictures go to `out/prove/<stage>/schermate/`
 * (`MOU_SCREENSHOT_DIR` is required: no default, so a run never overwrites an older proof) for a person to look at. Skipped by the normal e2e run.
 */

const here = path.dirname(fileURLToPath(import.meta.url));
const dirFromEnv = process.env.MOU_SCREENSHOT_DIR;
const dir = dirFromEnv ? path.resolve(here, '../../..', dirFromEnv) : '';

test.skip(process.env.MOU_SCREENSHOTS !== '1', 'screenshots only with npm run screenshots');
test.beforeAll(() => {
  if (process.env.MOU_SCREENSHOTS === '1' && !dirFromEnv) {
    throw new Error('imposta MOU_SCREENSHOT_DIR, per esempio out/prove/M4-b/schermate');
  }
});

interface Hook {
  state(): { pieces?: PiecesView; pattern?: PatternView };
  dispatch(c: object): void;
}

/** Every piece `ok` and, beside the table, flat and no longer `stale`. */
async function settled(page: Page, table: boolean): Promise<void> {
  await expect
    .poll(
      () =>
        page.evaluate((onTable) => {
          const s = (window as unknown as { __mouE2E: Hook }).__mouE2E.state();
          const pieces = s.pieces?.pieces ?? [];
          if (pieces.length === 0 || pieces.some((p) => p.status.type !== 'ok')) return false;
          if (!onTable) return true;
          const flat = s.pattern?.pieces ?? [];
          return flat.length === pieces.length && flat.every((p) => !p.stale && p.outline.count >= 3);
        }, table),
      { timeout: 30_000 },
    )
    .toBe(true);
  await frames(page, 6);
}

async function shot(page: Page, name: string): Promise<void> {
  await page.screenshot({ path: path.join(dir, `${name}.png`) });
}

const DESKTOP = { width: 1440, height: 900 };
const PHONE = { width: 390, height: 844 };

for (const [name, garment, mode, size, select] of [
  ['corpetto-pezzi', 'corpetto', 'pieces', DESKTOP, false],
  ['corpetto-cartamodello', 'corpetto', 'pattern', DESKTOP, false],
  ['corpetto-cartamodello-selezione', 'corpetto', 'pattern', DESKTOP, true],
  ['gonna-cartamodello', 'gonna', 'pattern', DESKTOP, false],
  ['corpetto-cartamodello-telefono', 'corpetto', 'pattern', PHONE, false],
  ['corpetto-cartamodello-selezione-telefono', 'corpetto', 'pattern', PHONE, true],
  ['corpetto-pezzi-telefono', 'corpetto', 'pieces', PHONE, false],
  ['corpetto-linee-telefono', 'corpetto', 'lines', PHONE, false],
  ['gonna-cartamodello-telefono', 'gonna', 'pattern', PHONE, false],
] as const) {
  test(`@screenshot ${name}`, async ({ page }) => {
    await page.setViewportSize(size);
    const errors = await boot(page, `e2e=1&esempio=${garment}`);
    await settled(page, false);
    await page.getByTestId(`mode-${mode}`).click();
    await settled(page, mode === 'pattern');
    if (select) {
      await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.dispatch({ type: 'selectPiece', id: 0 }));
      await frames(page, 6);
    }
    await shot(page, name);
    if (size === PHONE && mode === 'pattern') {
      // The same on the other tabs: the body, and the details of the table in their sheet.
      await page.getByTestId('tab-body').click();
      await frames(page, 4);
      await shot(page, `${name}-corpo`);
      await page.getByTestId('tab-table').click();
      await page.getByTestId('pattern-details-toggle').click();
      await frames(page, 4);
      await shot(page, `${name}-dettagli`);
    }
    expect(errors).toEqual([]);
  });
}

// The skirt as it is sewn and lengthened by 40 cm (margins 30 at the hem, 0 at the centre front,
// whose line is the fold), with the side seam of the front selected: its companion on the back
// lights up. With the core for real (M2-T25).
for (const [name, size] of [
  ['gonna-cartamodello-orlo', DESKTOP],
  ['gonna-cartamodello-orlo-telefono', PHONE],
] as const) {
  test(`@screenshot ${name}`, async ({ page }) => {
    await page.setViewportSize(size);
    const errors = await boot(page, 'e2e=1&esempio=gonna');
    await settled(page, false);
    await page.getByTestId('mode-pattern').click();
    await settled(page, true);
    const send = (c: object) => page.evaluate((cmd) => (window as unknown as { __mouE2E: Hook }).__mouE2E.dispatch(cmd), c);
    const pattern = await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern!);
    const front = pattern.pieces[0]!;
    const hem = front.edges.find((e) => e.hem)!.curve;
    let gesture = 990_000;
    const edit = async (e: object) => {
      gesture += 1;
      await send({ type: 'edit', edit: e, gesture });
      await send({ type: 'endGesture', gesture });
    };
    for (const p of pattern.pieces) {
      for (const e of p.edges) {
        if (e.hem) await edit({ type: 'setEdgeAllowance', edge: { piece: p.id, curve: e.curve }, mm: 30 });
      }
    }
    await edit({ type: 'setCurveDrop', curve: hem, mm: 400 });
    await frames(page, 6);
    const side = front.edges.find((e) => e.kind === 'seam')!.curve;
    const target = { type: 'edge', piece: front.id, curve: side };
    await send({ type: 'patternPointer', phase: 'down', gesture: 990_100, atMm: [0, 0], target });
    await send({ type: 'patternPointer', phase: 'up', gesture: 990_100, atMm: [0, 0], target });
    await settled(page, true);
    await shot(page, name);
    expect(errors).toEqual([]);
  });
}

// The skirt at half a circle with its hem selected (the readout "ventaglio 45° · mezza ruota" and the handles), and the waist of the
// skirt opened and gathered (the wave on the edge, "arricciare da … a … mm" and the switch). With the core for real (M3-T25, T27).
for (const [name, example, size, what] of [
  ['gonna-ruota-orlo', 'gonna-ruota', DESKTOP, 'hem'],
  ['gonna-ruota-orlo-telefono', 'gonna-ruota', PHONE, 'hem'],
  ['gonna-vita-arricciata', 'gonna', DESKTOP, 'waist'],
  ['gonna-vita-arricciata-telefono', 'gonna', PHONE, 'waist'],
] as const) {
  test(`@screenshot ${name}`, async ({ page }) => {
    await page.setViewportSize(size);
    const errors = await boot(page, `e2e=1&esempio=${example}`);
    await settled(page, false);
    await page.getByTestId('mode-pattern').click();
    await settled(page, true);
    const send = (c: object) => page.evaluate((cmd) => (window as unknown as { __mouE2E: Hook }).__mouE2E.dispatch(cmd), c);
    const pattern = await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern!);
    const front = pattern.pieces[0]!;
    const edge = what === 'hem' ? front.edges.find((e) => e.hem)! : front.edges.find((e) => e.kind === 'free' && !e.hem)!;
    let gesture = 991_000;
    const edit = async (e: object) => {
      gesture += 1;
      await send({ type: 'edit', edit: e, gesture });
      await send({ type: 'endGesture', gesture });
    };
    if (what === 'waist') {
      await edit({ type: 'setEdgeSpread', edge: { piece: front.id, curve: edge.curve }, ratio: 1.5 });
      await edit({ type: 'setEdgeGathered', edge: { piece: front.id, curve: edge.curve }, on: true });
    }
    await frames(page, 6);
    const target = { type: 'edge', piece: front.id, curve: edge.curve };
    await send({ type: 'patternPointer', phase: 'down', gesture: 991_900, atMm: [0, 0], target });
    await send({ type: 'patternPointer', phase: 'up', gesture: 991_900, atMm: [0, 0], target });
    await settled(page, true);
    await shot(page, name);
    if (size === PHONE) {
      await page.getByTestId('pattern-details-toggle').click();
      await frames(page, 4);
      await shot(page, `${name}-dettagli`);
    }
    expect(errors).toEqual([]);
  });
}

// The print bar with the sheets on the table, A4 for the bodice and A0 for the skirt (M2-T31).
for (const [name, garment, paper, size] of [
  ['corpetto-stampa-a4', 'corpetto', 'a4', DESKTOP],
  ['gonna-stampa-a0', 'gonna', 'a0', DESKTOP],
  ['corpetto-stampa-a4-telefono', 'corpetto', 'a4', PHONE],
  ['gonna-stampa-a0-telefono', 'gonna', 'a0', PHONE],
] as const) {
  test(`@screenshot ${name}`, async ({ page }) => {
    await page.setViewportSize(size);
    const errors = await boot(page, `e2e=1&esempio=${garment}`);
    await settled(page, false);
    await page.getByTestId('mode-pattern').click();
    await settled(page, true);
    await page.getByTestId('print-open').click();
    await page.getByTestId(`print-paper-${paper}`).click();
    await expect(page.getByTestId('print-sheets')).not.toHaveText('');
    await frames(page, 8);
    await shot(page, name);
    expect(errors).toEqual([]);
  });
}

// The skirt at size 54 lengthened by 40 cm on A0: the pieces no longer stand side by side, so they lie turned a
// quarter, one over the other, on one sheet (M3-T06).
for (const [name, size] of [
  ['gonna-stampa-a0-ruotata', DESKTOP],
  ['gonna-stampa-a0-ruotata-telefono', PHONE],
] as const) {
  test(`@screenshot ${name}`, async ({ page }) => {
    await page.setViewportSize(size);
    const errors = await boot(page, 'e2e=1&esempio=gonna');
    await settled(page, false);
    await page.getByTestId('mode-pattern').click();
    await settled(page, true);
    const hem = await page.evaluate(() => {
      const hook = (window as unknown as { __mouE2E: Hook }).__mouE2E;
      return hook.state().pattern!.pieces[0]!.edges.find((e) => e.hem)!.curve;
    });
    await dispatch(page, { type: 'applySize', size: 54, gesture: 990_200 });
    await dispatch(page, { type: 'endGesture', gesture: 990_200 });
    await settled(page, true);
    await dispatch(page, { type: 'edit', edit: { type: 'setCurveDrop', curve: hem, mm: 400 }, gesture: null });
    await settled(page, true);
    await page.getByTestId('print-open').click();
    await page.getByTestId('print-paper-a0').click();
    await expect(page.getByTestId('print-sheets')).not.toHaveText('');
    await frames(page, 8);
    const pieces = await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern!.pages!.pieces);
    expect(pieces.length).toBeGreaterThan(1);
    expect(pieces.every((p) => p.turned)).toBe(true);
    await shot(page, name);
    expect(errors).toEqual([]);
  });
}

// The print bar with warnings open (a bodice without darts pulls) and with a hem that does not fit.
for (const [suffix, size] of [['', DESKTOP], ['-telefono', PHONE]] as const) {
test(`@screenshot corpetto-stampa-avvisi${suffix}`, async ({ page }) => {
  await page.setViewportSize(size);
  const errors = await boot(page, 'e2e=1');
  await dispatch(page, { type: 'loadDocument', json: bodiceWithoutDarts() });
  await settled(page, false);
  await page.getByTestId('mode-pattern').click();
  await settled(page, true);
  await page.getByTestId('print-open').click();
  await expect(page.getByTestId('print-warnings')).toBeVisible({ timeout: 30_000 });
  await page.getByTestId('print-download').click();
  await frames(page, 8);
  await shot(page, `corpetto-stampa-avvisi${suffix}`);
  expect(errors).toEqual([]);
});

test(`@screenshot pantaloni-stampa-orlo${suffix}`, async ({ page }) => {
  await page.setViewportSize(size);
  const errors = await boot(page, 'e2e=1&esempio=pantaloni');
  await settled(page, false);
  await dispatch(page, { type: 'edit', edit: { type: 'setCurveDrop', curve: 1, mm: 900 }, gesture: null });
  await page.getByTestId('mode-pattern').click();
  await settled(page, true);
  await page.getByTestId('print-open').click();
  await expect(page.getByTestId('print-message')).toContainText('L’orlo allungato non entra', { timeout: 30_000 });
  await frames(page, 8);
  await shot(page, `pantaloni-stampa-orlo${suffix}`);
  expect(errors).toEqual([]);
});
}

for (const [name, size] of [
  ['corpo', DESKTOP],
  ['corpo-telefono', PHONE],
] as const) {
  test(`@screenshot ${name}`, async ({ page }) => {
    await page.setViewportSize(size);
    const errors = await boot(page);
    await expect(page.getByTestId('form-switch')).toBeVisible();
    await frames(page, 6);
    await shot(page, name);
    expect(errors).toEqual([]);
  });
}

for (const [name, size] of [
  ['inizio', DESKTOP],
  ['inizio-telefono', PHONE],
] as const) {
  test(`@screenshot ${name}`, async ({ page }) => {
    await page.setViewportSize(size);
    const errors = await boot(page);
    await expect(page.getByTestId('guide-pills')).toBeVisible();
    await page.getByTestId(size === PHONE ? 'more' : 'examples').click();
    await frames(page, 6);
    await shot(page, name);
    expect(errors).toEqual([]);
  });
}

/** Screen position of a point of the table (mm), from the mat that the table draws at (0, 0). */
async function tablePoint(page: Page, mm: [number, number]): Promise<{ x: number; y: number }> {
  const mat = (await page.locator('.pt-mat').boundingBox())!;
  const table = await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern!.tableMm);
  const k = mat.width / table[0];
  return { x: mat.x + mm[0] * k, y: mat.y + mm[1] * k };
}

// The sample table of the fake client (`?tavolo=finto`): margins, cut line, letters, grain line,
// a piece as a mirrored pair. For the table while the core still sends no cut line and no seams.
for (const [name, size, step] of [
  ['tavolo-finto', DESKTOP, 'rest'],
  ['tavolo-finto-telefono', PHONE, 'rest'],
  ['tavolo-finto-bordo', DESKTOP, 'edge'],
  ['tavolo-finto-margine', DESKTOP, 'margin'],
  ['tavolo-finto-orlo', DESKTOP, 'hem'],
  ['tavolo-finto-orlo-telefono', PHONE, 'hem'],
] as const) {
  test(`@screenshot ${name}`, async ({ page }) => {
    await page.setViewportSize(size);
    const errors = await boot(page, 'e2e=1&tavolo=finto');
    await expect(page.getByTestId('pattern-table')).toBeVisible();
    await frames(page, 4);
    if (step === 'edge') {
      const p = await tablePoint(page, [30 + 251, 30 + 240]);
      await page.mouse.click(p.x, p.y);
      await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.dispatch({ type: 'selectPiece', id: 1 }));
    }
    if (step === 'margin') {
      const from = await tablePoint(page, [30 + 266, 30 + 300]);
      await page.mouse.move(from.x, from.y);
      await page.mouse.down();
      await page.mouse.move(from.x + 14, from.y, { steps: 4 });
    }
    if (step === 'hem') {
      const from = await tablePoint(page, [30 + 130, 30 + 600]);
      await page.mouse.move(from.x, from.y);
      await page.mouse.down();
      await page.mouse.move(from.x, from.y + 30, { steps: 4 });
    }
    await frames(page, 6);
    await shot(page, name);
    if (step === 'margin' || step === 'hem') await page.mouse.up();
    expect(errors).toEqual([]);
  });
}

// The mirror (M3-T17), with the core for real: half a front traced with the pen, the switch in Linee, the piece on the
// fold on the table, the row of the centre edge with its three chips. Then the same on a phone.
for (const [suffix, size] of [['', DESKTOP], ['-telefono', PHONE]] as const) {
  test(`@screenshot specchio${suffix}`, async ({ page }) => {
    await page.setViewportSize(DESKTOP); // the pen works on the desktop layout: the phone is only looked at afterwards
    const errors = await boot(page, 'e2e=1&ripresa=no');
    await halfFront(page);
    await settled(page, false);
    await page.setViewportSize(size);
    await page.getByTestId('mode-lines').click();
    await frames(page, 8);
    await shot(page, `specchio-linee${suffix}`);
    await page.getByTestId('mode-pattern').click();
    await settled(page, true);
    await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.dispatch({ type: 'selectPiece', id: 0 }));
    await frames(page, 6);
    await shot(page, `specchio-tavolo${suffix}`);
    const fold = await page.evaluate(() => {
      const piece = (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern!.pieces[0]!;
      return piece.edges.find((e) => e.kind === 'fold')!.curve;
    });
    await page.evaluate((curve) => {
      const hook = (window as unknown as { __mouE2E: Hook }).__mouE2E;
      const target = { type: 'edge', piece: 0, curve };
      hook.dispatch({ type: 'patternPointer', phase: 'down', gesture: 995_000, atMm: [0, 0], target });
      hook.dispatch({ type: 'patternPointer', phase: 'up', gesture: 995_000, atMm: [0, 0], target });
    }, fold);
    await frames(page, 6);
    if (size === PHONE) await page.getByTestId('pattern-details-toggle').click();
    await frames(page, 4);
    await shot(page, `specchio-bordo${suffix}`);
    await dispatch(page, { type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece: 0, curve: fold }, kind: 'seam' }, gesture: null });
    await settled(page, true);
    await shot(page, `specchio-cucitura${suffix}`);
    await dispatch(page, { type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece: 0, curve: fold }, kind: 'fold' }, gesture: null });
    await settled(page, true);
    await page.getByTestId('print-open').click();
    await expect(page.getByTestId('print-sheets')).not.toHaveText('', { timeout: 30_000 });
    await frames(page, 8);
    await shot(page, `specchio-stampa${suffix}`);
    expect(errors).toEqual([]);
  });
}

// What the table says about a piece that cannot lie on the fold (the fake client: the real core has no such piece to
// trace by hand), on the table and with the print bar open.
for (const [suffix, size] of [['', DESKTOP], ['-telefono', PHONE]] as const) {
  test(`@screenshot specchio-rifiuto${suffix}`, async ({ page }) => {
    await page.setViewportSize(size);
    const errors = await boot(page, 'e2e=1&tavolo=finto&specchio=1&piega=twoFolds');
    await expect(page.getByTestId('pattern-table')).toBeVisible();
    await frames(page, 6);
    await shot(page, `specchio-rifiuto${suffix}`);
    await page.getByTestId('print-open').click();
    await frames(page, 8);
    await shot(page, `specchio-rifiuto-stampa${suffix}`);
    expect(errors).toEqual([]);
  });
}

// The fit (M3-T32): the panel with the ease at 10 mm and its gains, desktop and phone.
for (const [suffix, size] of [['', DESKTOP], ['-telefono', PHONE]] as const) {
  test(`@screenshot vestibilita${suffix}`, async ({ page }) => {
    await page.setViewportSize(size);
    const errors = await boot(page, 'e2e=1&ripresa=no');
    await page.getByTestId('ease-10').click();
    await expect(page.getByTestId('ease-gain')).toContainText('al seno');
    await frames(page, 8);
    await shot(page, `vestibilita${suffix}`);
    expect(errors).toEqual([]);
  });
}

// The ease as a shell (M4-T33): the body from the front at 0 and at 20 mm, the same opaque body,
// at 20 mm a translucent shell around it.
for (const mm of [0, 20] as const) {
  test(`@screenshot vestibilita-guscio-${mm}`, async ({ page }) => {
    await page.setViewportSize(DESKTOP);
    const errors = await boot(page, 'e2e=1&ripresa=no');
    if (mm > 0) await page.getByTestId(`ease-${mm}`).click();
    await expect(page.getByTestId('ease-value')).toHaveText(`${mm} mm`);
    await frames(page, 8);
    await shot(page, `vestibilita-guscio-${mm}`);
    expect(errors).toEqual([]);
  });
}

// "Ricalca" (M3-T32): the pen over the waist on the desktop, a finger on the waist on the phone.
for (const [suffix, size] of [['', DESKTOP], ['-telefono', PHONE]] as const) {
  test(`@screenshot ricalca${suffix}`, async ({ page }) => {
    await page.setViewportSize(size);
    const errors = await boot(page, 'e2e=1&ripresa=no');
    await page.getByTestId('mode-lines').click();
    const a = await anchors(page);
    await dispatch(page, { type: 'setAnchors', enabled: false });
    const cdp = await page.context().newCDPSession(page);
    if (size === DESKTOP) {
      await new Pen(cdp, page).hover({ x: a.bustApexL!.x, y: a.waistFront!.y });
    } else {
      // On a phone at full body the torso is 60 px wide and a finger snaps to landmarks: a pinch brings it close first.
      const box = (await page.getByTestId('viewport-canvas').boundingBox())!;
      const c = { x: box.x + box.width / 2, y: a.waistFront!.y };
      await touch(cdp, 'touchStart', [{ x: c.x - 20, y: c.y, id: 1 }, { x: c.x + 20, y: c.y, id: 2 }]);
      for (let i = 1; i <= 8; i++) {
        await touch(cdp, 'touchMove', [{ x: c.x - 20 - i * 12, y: c.y, id: 1 }, { x: c.x + 20 + i * 12, y: c.y, id: 2 }]);
        await frames(page, 1);
      }
      await touch(cdp, 'touchEnd', []);
      await frames(page, 6);
      const z = await anchors(page);
      await dispatch(page, { type: 'setAnchors', enabled: false });
      const x0 = z.waistFront!.x;
      const x1 = z.waistSideL!.x;
      const at = { x: x0 + (x1 - x0) * 0.6, y: z.waistFront!.y };
      await touch(cdp, 'touchStart', [{ id: 1, ...at }]);
      await touch(cdp, 'touchEnd', []);
      await frames(page, 4);
    }
    await expect(page.getByTestId('trace-chip')).toBeVisible();
    await frames(page, 6);
    await shot(page, `ricalca${suffix}`);
    expect(errors).toEqual([]);
  });
}

// "Addosso" (M4-T11): the real core with the switch on (today: the sentence "Non ancora in questa versione"), and the fake client
// to show "cade" and "fermo" (`?tavolo=finto`, Cartamodello, with the 3D body tab on the phone).
for (const [name, size] of [
  ['addosso-non-disponibile', DESKTOP],
  ['addosso-non-disponibile-telefono', PHONE],
] as const) {
  test(`@screenshot ${name}`, async ({ page }) => {
    await page.setViewportSize(size);
    // Half a front, Specchio on: the real core puts it on and it slides off the body ("fellOff"). With the Specchio
    // turned off first the piece is `notWearable` and the sentence is "Non c’è ancora un capo da mettere addosso", so no invite here.
    await page.setViewportSize(DESKTOP); // the pen works on the desktop layout
    const errors = await boot(page, 'e2e=1&ripresa=no');
    await halfFront(page);
    await settled(page, false);
    await page.setViewportSize(size);
    await page.getByTestId('mode-body').click();
    await page.getByTestId('worn-switch').click();
    await expect(page.getByTestId('worn-note')).toContainText('scivola via', { timeout: 30_000 });
    await expect(page.getByTestId('worn-switch')).toHaveAttribute('aria-checked', 'true');
    await frames(page, 6);
    await shot(page, name);
    expect(errors).toEqual([]);
  });
}

for (const [name, size, step] of [
  ['addosso-cade', DESKTOP, 1],
  ['addosso-fermo', DESKTOP, 2],
  ['addosso-cade-telefono', PHONE, 1],
  ['addosso-fermo-telefono', PHONE, 2],
] as const) {
  test(`@screenshot ${name}`, async ({ page }) => {
    await page.setViewportSize(size);
    const errors = await boot(page, 'e2e=1&tavolo=finto');
    if (size === PHONE) await page.getByTestId('tab-body').click();
    await page.getByTestId('worn-switch').click();
    for (let i = 0; i < step; i++) {
      await page.evaluate(() => (window as unknown as { __mouE2E: { client: { advanceDrape(): void } } }).__mouE2E.client.advanceDrape());
    }
    await expect(page.getByTestId('worn-redrape')).toBeVisible();
    await frames(page, 4);
    await shot(page, name);
    expect(errors).toEqual([]);
  });
}

// "Addosso" with the real core (M4 stage A): the mirrored examples worn and still, and Linee where there is no garment.
for (const [name, example, size] of [
  ['addosso-gonna', 'gonna', DESKTOP],
  ['addosso-corpetto', 'corpetto', DESKTOP],
  ['addosso-abito', 'abito', DESKTOP],
] as const) {
  test(`@screenshot ${name}`, async ({ page }) => {
    await page.setViewportSize(size);
    const errors = await boot(page, `e2e=1&esempio=${example}`);
    await settled(page, false);
    await page.getByTestId('worn-switch').click();
    await expect(page.getByTestId('worn-redrape')).toBeVisible({ timeout: 30_000 });
    await frames(page, 6);
    await shot(page, name);
    expect(errors).toEqual([]);
  });
}

// A lengthened hem on the body (M4-T34, D98): the example "Abito" at 38 in Linee, the fringe under
// the hem of the skirt band; then the line selected, its words in the contextual bar.
test('@screenshot orlo-allungato', async ({ page }) => {
  await page.setViewportSize(DESKTOP);
  const errors = await boot(page, 'e2e=1&esempio=abito');
  await page.getByTestId('size-38').click();
  await page.getByTestId('mode-lines').click();
  await settled(page, false);
  await shot(page, 'orlo-allungato');
  await dispatch(page, { type: 'selectCurve', id: 11 });
  await expect(page.getByTestId('ctx-hem')).toBeVisible();
  await frames(page, 6);
  await shot(page, 'orlo-allungato-selezione');
  expect(errors).toEqual([]);
});

test('@screenshot addosso-linee-senza-capo', async ({ page }) => {
  await page.setViewportSize(DESKTOP);
  const errors = await boot(page, 'e2e=1');
  await page.getByTestId('mode-lines').click();
  await frames(page, 6);
  await shot(page, 'addosso-linee-senza-capo');
  expect(errors).toEqual([]);
});

// "Addosso" with the core for real (M4-T19): the dress of the example "Abito" a moment after it starts to fall, and still.
for (const [suffix, size] of [['', DESKTOP], ['-telefono', PHONE]] as const) {
  test(`@screenshot caduta-abito${suffix}`, async ({ page }) => {
    test.setTimeout(180_000);
    await page.setViewportSize(size);
    const errors = await boot(page, 'e2e=1&esempio=abito');
    await page.getByTestId('mode-body').click();
    await page.getByTestId('worn-switch').click();
    const card = page.getByTestId('worn-card');
    await expect(card).toHaveAttribute('data-state', 'falling', { timeout: 60_000 });
    await frames(page, 45);
    await shot(page, `caduta-abito${suffix}`);
    await expect(card).toHaveAttribute('data-state', 'still', { timeout: 120_000 });
    await frames(page, 6);
    await shot(page, `fermo-abito${suffix}`);
    expect(errors).toEqual([]);
  });
}

// A fabric other than Tela on the worn dress (M4-T24).
for (const [suffix, size] of [['', DESKTOP], ['-telefono', PHONE]] as const) {
  test(`@screenshot addosso-seta${suffix}`, async ({ page }) => {
    test.setTimeout(240_000);
    await page.setViewportSize(size);
    const errors = await boot(page, 'e2e=1&esempio=abito');
    await page.getByTestId('mode-body').click();
    await page.getByTestId('worn-switch').click();
    await expect(page.getByTestId('worn-card')).toHaveAttribute('data-state', 'still', { timeout: 120_000 });
    await page.getByTestId('fabric-seta').click();
    await expect(page.getByTestId('worn-card')).toHaveAttribute('data-state', 'still', { timeout: 120_000 });
    await frames(page, 30);
    await shot(page, `addosso-seta${suffix}`);
    expect(errors).toEqual([]);
  });
}

test('@screenshot guida: the eleven steps of the first garment, desktop', async ({ page }) => {
  await page.setViewportSize(DESKTOP);
  const walk = await walkFirstGarment(page, (name) => shot(page, name));
  expect(walk.errors).toEqual([]);
});

// The curated table (M5-T10): the ready line, the fabric and the order of sewing, desktop and phone.
for (const [suffix, size] of [['', DESKTOP], ['-telefono', PHONE]] as const) {
  test(`@screenshot tavolo-curato${suffix}`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize(size);
    const errors = await boot(page, 'e2e=1&esempio=abito');
    await settled(page, false);
    await page.getByTestId('mode-pattern').click();
    await settled(page, true);
    await expect(page.getByTestId('ready-fabric')).toBeVisible();
    await page.getByTestId('ready-sewing-toggle').click();
    await frames(page, 8);
    await shot(page, `tavolo-curato${suffix}`);
    expect(errors).toEqual([]);
  });
}

// The print bar with three sizes on the same sheets (M5-T10).
for (const [suffix, size] of [['', DESKTOP], ['-telefono', PHONE]] as const) {
  test(`@screenshot stampa-tre-taglie${suffix}`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize(size);
    const errors = await boot(page, 'e2e=1&esempio=abito');
    await settled(page, false);
    await page.getByTestId('mode-pattern').click();
    await settled(page, true);
    await page.getByTestId('print-open').click();
    await page.getByTestId('print-paper-a0').click();
    await expect.poll(async () => page.locator('[data-testid^="print-size-"][aria-pressed="true"]').count()).toBe(1);
    const current = await page.locator('[data-testid^="print-size-"][aria-pressed="true"]').getAttribute('data-testid');
    for (const n of [42, 44, 46]) if (`print-size-${n}` !== current) await page.getByTestId(`print-size-${n}`).click();
    await frames(page, 8);
    await shot(page, `stampa-tre-taglie${suffix}`);
    expect(errors).toEqual([]);
  });
}
