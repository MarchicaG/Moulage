import { expect, test, type Page } from '@playwright/test';
import type { Event, UiUpdate } from '../src/generated';
import { CENTRE_FRONT } from '../src/generated';
import { boot, dispatch, halfFront, state } from './helpers';

/**
 * The switch "Specchio", the fold on the table and the chips of the centre, from the screen with
 * the core for real (M3-T17): a new project has the mirror on; half a front traced with the pen
 * is cut on the fold, with its other half lighter; a tap on the fold shows Piega / Cucitura /
 * Aperto; each choice is one step of Annulla; the PDF says "Tagliare 1 sulla piega".
 */

interface Hook {
  state(): Pick<UiUpdate, 'pieces' | 'pattern' | 'lines' | 'interaction' | 'history'>;
  lastExport(): Event | null;
  takeExport(): number[];
}

const hook = (page: Page): Promise<ReturnType<Hook['state']>> =>
  page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state());

test('?specchio=0 starts with the Specchio off, and the switch turns it on', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&ripresa=no&specchio=0');
  await expect.poll(async () => (await state(page)).lines.symmetry).toBe(false);
  await page.getByTestId('mode-lines').click();
  await expect(page.getByTestId('mirror-switch')).toHaveAttribute('aria-checked', 'false');
  await expect(page.getByTestId('mirror-help')).toContainText('Spento');
  await page.getByTestId('mirror-switch').click();
  await expect.poll(async () => (await state(page)).lines.symmetry).toBe(true);
  expect(errors).toEqual([]);
});

test('half a front: on the fold with its other half; the chips change the centre, one undo each; the PDF says so', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&ripresa=no');
  expect((await state(page)).lines.symmetry).toBe(true);
  await halfFront(page);
  await expect.poll(async () => (await hook(page)).pieces?.pieces[0]?.status.type, { timeout: 5000 }).toBe('ok');
  await expect(page.getByTestId('cut-note')).toHaveText('Tagliare 1 sulla piega');

  // The table: the piece on the fold with its other half.
  await page.getByTestId('mode-pattern').click();
  await expect
    .poll(async () => {
      const p = (await hook(page)).pattern?.pieces[0];
      return p !== undefined && !p.stale && p.outline.count > 2 && p.unfolded.count > 2;
    }, { timeout: 30_000 })
    .toBe(true);
  const piece = (await hook(page)).pattern!.pieces[0]!;
  expect(piece.refused).toBeNull();
  const id = piece.id;
  await expect(page.getByTestId(`table-piece-${id}`)).toHaveAttribute('data-fold', 'true');
  await expect(page.getByTestId(`other-half-${id}`)).toHaveCount(1);
  await expect(page.getByTestId(`fold-label-${id}`)).toHaveText('piega');
  if ((await page.getByTestId('pattern-legend-toggle').count()) > 0) await page.getByTestId('pattern-legend-toggle').click();
  await expect(page.getByTestId('pattern-legend')).toContainText('Piega');
  // A tap inside the piece selects it: the row over the table says how it is cut.
  const half = (await page.getByTestId(`table-piece-${id}`).locator('.pt-fill').boundingBox())!;
  await page.mouse.click(half.x + half.width * 0.5, half.y + half.height * 0.6);
  await expect.poll(async () => (await hook(page)).interaction?.selection).toMatchObject({ type: 'piece', id });
  await expect(page.getByTestId('cut-note')).toHaveText('Tagliare 1 sulla piega');
  expect((await hook(page)).pieces?.pieces[0]?.cut).toBe('fold');
  const foldIndex = piece.edges.findIndex((e) => e.kind === 'fold');
  expect(foldIndex).toBeGreaterThanOrEqual(0);
  expect(piece.edges[foldIndex]!.centre).toBe(CENTRE_FRONT);

  // A tap on the fold selects it: three chips, Piega lit, a line that says what it is. The margin cannot be dragged.
  const fold = (await page.getByTestId(`edge-${id}-${foldIndex}`).boundingBox())!;
  await expect(page.getByTestId(`margin-${id}-${CENTRE_FRONT}`)).toHaveCount(0);
  await page.mouse.click(fold.x + fold.width / 2, fold.y + fold.height / 2);
  await expect.poll(async () => (await hook(page)).interaction?.selection).toMatchObject({ type: 'edge', piece: id });
  await expect(page.getByTestId('centre-fold')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('centre-help')).toHaveText('Piega: si taglia sul tessuto piegato in doppio, senza cucitura.');
  await expect(page.getByTestId('edge-readout')).toContainText('Piega · ');
  const steps = async (): Promise<unknown> => (await hook(page)).history?.undoLabel;

  // Cucitura: the other half goes, the centre has its letter, the piece is cut as a pair.
  await page.getByTestId('centre-seam').click();
  await expect.poll(steps).toEqual({ type: 'setCentre' });
  await expect(page.getByTestId('centre-seam')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('centre-help')).toHaveText('Cucitura: le due metà si cuciono al centro.');
  await expect(page.getByTestId(`other-half-${id}`)).toHaveCount(0);
  await expect(page.locator('[data-testid^="seam-label-"]').first()).toBeVisible();
  await expect(page.getByTestId('edge-readout')).toContainText('Cucitura A · ');
  // How the piece is cut is said when the piece is selected, not over the tools of its edge.
  await expect(page.getByTestId('cut-note')).toHaveCount(0);
  const edge = (await hook(page)).interaction!.selection as { piece: number; curve: number };
  await dispatch(page, { type: 'selectPiece', id });
  await expect(page.getByTestId('cut-note')).toHaveText('Tagliare 2, uno in specchio');
  for (const phase of ['down', 'up']) await dispatch(page, { type: 'patternPointer', phase, gesture: 9001, atMm: [0, 0], target: { type: 'edge', piece: edge.piece, curve: edge.curve } });
  expect((await hook(page)).pieces?.pieces[0]?.cut).toBe('pair');

  // Aperto: a free edge, no letter.
  await page.getByTestId('centre-open').click();
  await expect(page.getByTestId('centre-open')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('edge-readout')).toContainText('Centro aperto');
  await expect(page.locator('[data-testid^="seam-label-"]')).toHaveCount(0);

  // Annulla, twice: Cucitura, then Piega with its other half again.
  await page.getByTestId('undo').click();
  await expect(page.getByTestId('centre-seam')).toHaveAttribute('aria-pressed', 'true');
  await page.getByTestId('undo').click();
  await expect(page.getByTestId('centre-fold')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId(`other-half-${id}`)).toHaveCount(1);
  await expect.poll(async () => (await hook(page)).pieces?.pieces[0]?.cut).toBe('fold');

  // The PDF: half the piece, "Tagliare 1 sulla piega".
  await dispatch(page, { type: 'exportPdf', paper: 'a4', title: 'Mezzo davanti' });
  await expect.poll(async () => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.lastExport()), { timeout: 30_000 }).not.toBeNull();
  const bytes = await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.takeExport());
  expect(Buffer.from(bytes).toString('latin1')).toContain('(Tagliare 1 sulla piega)');
  expect(errors).toEqual([]);
});

test('a piece that cannot lie on the fold says what to do on the table and in the print bar, and points at its centre', async ({ page }) => {
  // The sample table of the fake client: the waistband touches both centres and is on the fold at the front.
  const errors = await boot(page, 'e2e=1&tavolo=finto&specchio=1&piega=twoFolds');
  await expect(page.getByTestId('pattern-status')).toContainText(
    'Cinturino: tocca il centro davanti e il centro dietro: non può stare sulla piega da tutti e due i lati. Scegli Cucitura o Aperto per uno dei due.',
  );
  await page.getByTestId('print-open').click();
  await expect(page.getByTestId('print-message')).toContainText(
    'Cinturino tocca il centro davanti e il centro dietro: non può stare sulla piega da tutti e due i lati. Scegli Cucitura o Aperto per uno dei due, poi stampa.',
  );
  // The piece and its centre are selected, with the chips to change it.
  await expect.poll(async () => (await hook(page)).interaction?.selection).toMatchObject({ type: 'edge', piece: 2, curve: CENTRE_FRONT });
  await expect(page.getByTestId('centre-chips')).toBeVisible();
  await page.getByTestId('centre-seam').click();
  await expect(page.getByTestId('centre-seam')).toHaveAttribute('aria-pressed', 'true');
  expect(errors).toEqual([]);
});
