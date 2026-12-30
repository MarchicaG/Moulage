import { expect, test } from '@playwright/test';
import type { Event, UiUpdate } from '../src/generated';
import { readFileSync } from 'node:fs';
import { boot, bodiceWithoutDarts, dispatch } from './helpers';

/** The print with the core for real (M2-T30): the preview of the sheets and the PDF on the second binary channel. */

interface Hook {
  state(): Pick<UiUpdate, 'pieces' | 'pattern'>;
  lastExport(): Event | null;
  takeExport(): number[];
}

/** The pages of the cover, as many as its text takes: those before the one that says "foglio 1 di". */
function coverPages(pdf: string): number {
  const first = pdf.split('\nstream\n').slice(1).findIndex((page) => page.includes(' foglio 1 di '));
  expect(first).toBeGreaterThan(0);
  return first;
}

test('?esempio=corpetto: the sheets on the table, then a PDF with the pages announced', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&esempio=corpetto');
  await expect
    .poll(async () => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pieces?.pieces.length ?? 0), { timeout: 20_000 })
    .toBe(2);
  await page.getByTestId('mode-pattern').click();

  await dispatch(page, { type: 'previewPrint', paper: 'a4' });
  // The preview of the settled table: both pieces flattened and placed on the sheets.
  await expect
    .poll(
      async () =>
        page.evaluate(() => {
          const pattern = (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern;
          const flat = pattern !== undefined && pattern.pieces.length === 2 && pattern.pieces.every((p) => !p.stale);
          return flat ? (pattern.pages?.pieces.length ?? 0) : 0;
        }),
      { timeout: 30_000 },
    )
    .toBe(2);
  const pages = (await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state().pattern!.pages))!;
  expect(pages.paper).toBe('a4');
  expect(pages.blocked).toBeNull();
  expect(pages.sheets.length).toBeGreaterThan(0);

  await dispatch(page, { type: 'exportPdf', paper: 'a4', title: 'Corpetto' });
  await expect.poll(async () => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.lastExport()), { timeout: 30_000 }).not.toBeNull();
  const event = (await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.lastExport()))!;
  expect(event.type).toBe('exportReady');
  if (event.type !== 'exportReady') return;
  expect(event.paper).toBe('a4');
  // The example went on the body of a new document (M2 review M1).
  expect(event.size).toBe(42);
  expect(event.warnings).toEqual(pages.warnings);
  const bytes = await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.takeExport());
  expect(bytes.length).toBe(event.bytes);
  const text = Buffer.from(bytes).toString('latin1');
  expect(text.startsWith('%PDF-')).toBe(true);
  const count = (text.match(/\/Type \/Page[\n ]/g) ?? []).length;
  expect(count).toBe(event.pages);
  // The test square of the cover, 100 mm: 283.465 pt (`re` is the rectangle operator).
  expect(text).toContain('283.465 283.465 re');
  // The settled pattern lays out like the preview: the pages of the cover, then one per sheet.
  expect(event.pages).toBe(pages.sheets.length + coverPages(text));
  // Taken once.
  expect(await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.takeExport())).toHaveLength(0);
  expect(errors).toEqual([]);
});

interface UiHook {
  state(): Pick<UiUpdate, 'pieces' | 'pattern' | 'interaction'>;
}
const hook = (page: import('@playwright/test').Page) => page.evaluate(() => (window as unknown as { __mouE2E: UiHook }).__mouE2E.state());

test('Stampa bar: sheets on the table, a download that is a PDF, and the preview off on closing', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&esempio=corpetto');
  await expect
    .poll(async () => (await hook(page)).pieces?.pieces.length ?? 0, { timeout: 20_000 })
    .toBe(2);
  await page.getByTestId('mode-pattern').click();
  await expect
    .poll(async () => {
      const p = (await hook(page)).pattern;
      return p !== undefined && p.pieces.length === 2 && p.pieces.every((q) => !q.stale);
    }, { timeout: 30_000 })
    .toBe(true);

  await page.getByTestId('print-open').click();
  await page.getByTestId('print-paper-a4').click();
  await expect.poll(async () => (await hook(page)).pattern?.pages?.sheets.length ?? 0, { timeout: 30_000 }).toBe(6);
  const sheets = (await hook(page)).pattern!.pages!.sheets.length;
  await expect(page.getByTestId('print-sheets')).toHaveText(`Servono ${sheets} fogli.`);
  // The sheets are those to tape together: the instructions take paper too, and the bar says so.
  const { pdf } = (await hook(page)).pattern!.pages!;
  expect(pdf!.sheets).toBe(sheets);
  const all = pdf!.sheets + pdf!.instructions;
  await expect(page.getByTestId('print-cover')).toHaveText(`Con le istruzioni, ${all} pagine.`);
  await expect(page.getByTestId('print-sheets-layer')).toBeVisible();
  await expect(page.getByTestId('sheet-A1')).toBeAttached();

  const download = page.waitForEvent('download');
  await page.getByTestId('print-title').fill('Corpetto');
  await page.getByTestId('print-download').click();
  await expect(page.getByTestId('print-message')).toContainText(`PDF pronto: ${all} pagine.`);
  const file = await download;
  expect(file.suggestedFilename()).toBe('corpetto-42-a4.pdf');
  const path = await file.path();
  const text = (await import('node:fs')).readFileSync(path).toString('latin1');
  expect(text.startsWith('%PDF-')).toBe(true);
  const count = (text.match(/\/Type \/Page[\n ]/g) ?? []).length;
  expect(count).toBe(sheets + coverPages(text));
  expect(text).toContain('283.465 283.465 re');
  await expect(page.getByTestId('print-message')).toContainText(`PDF pronto: ${count} pagine.`);

  await page.getByTestId('print-title').fill('Il mio corpetto');
  const named = page.waitForEvent('download');
  await page.getByTestId('print-download').click();
  expect((await named).suggestedFilename()).toBe('il-mio-corpetto-42-a4.pdf');

  await page.getByTestId('print-close').click();
  await expect.poll(async () => (await hook(page)).pattern?.pages ?? null).toBeNull();
  await expect(page.getByTestId('print-sheets-layer')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('Stampa bar: an empty document says what to do', async ({ page }) => {
  const errors = await boot(page, 'e2e=1');
  await page.getByTestId('mode-pattern').click();
  await page.getByTestId('print-open').click();
  await expect(page.getByTestId('print-message')).toHaveText('Non c’è ancora nessun pezzo: crea un pezzo in Pezzi.');
  await page.getByTestId('print-download').click();
  await expect(page.getByTestId('print-message')).toHaveText('Non c’è ancora nessun pezzo: crea un pezzo in Pezzi.');
  expect(errors).toEqual([]);
});

test('Stampa bar: a pulling piece is listed, "Scarica comunque" asks a second tap, and the PDF says it had warnings', async ({ page }) => {
  const errors = await boot(page, 'e2e=1');
  await dispatch(page, { type: 'loadDocument', json: bodiceWithoutDarts() });
  await expect.poll(async () => (await hook(page)).pieces?.pieces.length ?? 0, { timeout: 20_000 }).toBe(2);
  await page.getByTestId('mode-pattern').click();
  await page.getByTestId('print-open').click();
  await expect
    .poll(async () => {
      const p = (await hook(page)).pattern;
      return p !== undefined && p.pieces.length === 2 && p.pieces.every((q) => !q.stale) ? (p.pages?.warnings.length ?? 0) : -1;
    }, { timeout: 30_000 })
    .toBeGreaterThan(0);
  const warnings = (await hook(page)).pattern!.pages!.warnings;
  expect(warnings.some((w) => w.type === 'tight')).toBe(true);

  const list = page.getByTestId('print-warnings');
  await expect(list).toContainText('tira del');
  await expect(list).toContainText('In Linee, traccia una pince da quel punto a un bordo del pezzo.');
  const button = page.getByTestId('print-download');
  await expect(button).toHaveText('Scarica comunque');

  // Touching the sentence selects the piece.
  await list.getByRole('button').first().click();
  await expect.poll(async () => (await hook(page)).interaction?.selection?.type).toBe('piece');

  // First tap: nothing is downloaded, the question is in the bar.
  let downloads = 0;
  page.on('download', () => downloads++);
  await button.click();
  await expect(page.getByTestId('print-confirm')).toBeVisible();
  await expect(button).toHaveText('Scarica comunque: tocca ancora');
  expect(downloads).toBe(0);

  const download = page.waitForEvent('download');
  await button.click();
  const file = await download;
  const text = readFileSync((await file.path())!).toString('latin1');
  expect(text.startsWith('%PDF-')).toBe(true);
  expect(text).toContain('283.465 283.465 re');
  const open = warnings.filter((w) => w.type !== 'snug' && w.type !== 'loose').length;
  await expect(page.getByTestId('print-message')).toContainText(`PDF scaricato con ${open} ${open === 1 ? 'avviso' : 'avvisi'}: `);
  await expect(page.getByTestId('print-message')).toContainText('tira del');
  expect(errors).toEqual([]);
});

test('Stampa bar: a hem that does not fit blocks the print with a sentence and the piece selected', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&esempio=pantaloni');
  await expect.poll(async () => (await hook(page)).pieces?.pieces.length ?? 0, { timeout: 20_000 }).toBe(2);
  // A long hem on the legs, written as a value of the document: one of the pieces refuses it.
  await dispatch(page, { type: 'edit', edit: { type: 'setCurveDrop', curve: 1, mm: 900 }, gesture: null });
  await page.getByTestId('mode-pattern').click();
  await page.getByTestId('print-open').click();
  await expect
    .poll(async () => (await hook(page)).pattern?.pages?.blocked?.type ?? null, { timeout: 30_000 })
    .toBe('hemRefused');
  const blocked = (await hook(page)).pattern!.pages!.blocked!;
  expect(blocked.type).toBe('hemRefused');
  await expect(page.getByTestId('print-message')).toContainText('L’orlo allungato non entra in ');
  await expect(page.getByTestId('print-message')).toContainText('accorcialo trascinando la maniglia');
  if (blocked.type === 'hemRefused') {
    await expect.poll(async () => JSON.stringify((await hook(page)).interaction?.selection)).toContain(String(blocked.piece));
  }
  await page.getByTestId('print-download').click();
  await expect(page.getByTestId('print-message')).toContainText('prima di stampare');
  expect(errors).toEqual([]);
});

test('Stampa bar: "PDF pronto" goes away with a change of the garment, and the bar with another garment', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&esempio=corpetto');
  await page.getByTestId('mode-pattern').click();
  await expect(page.getByTestId('ready-line')).toHaveAttribute('data-tone', 'ok', { timeout: 30_000 });
  await page.getByTestId('print-open').click();
  const message = page.getByTestId('print-message');
  const print = async () => {
    const download = page.waitForEvent('download', { timeout: 30_000 });
    await page.getByTestId('print-download').click();
    await download;
    await expect(message).toContainText('PDF pronto');
  };

  await print();
  await dispatch(page, { type: 'edit', edit: { type: 'setMeasurement', key: 'waist', valueMm: 720 }, gesture: null });
  await expect(message).toHaveCount(0);
  await expect(page.getByTestId('print-bar')).toBeVisible();
  // A waist of its own is no size: where the others were, the way to have them back.
  await expect(page.getByTestId('print-sizes')).toHaveCount(0);
  await expect(page.getByTestId('print-own-measures')).toContainText('scegli prima una taglia in Corpo');
  await page.getByTestId('undo').click();
  await expect(page.getByTestId('ready-line')).toHaveAttribute('data-tone', 'ok', { timeout: 30_000 });
  await print();

  await page.getByTestId('examples').click();
  await page.getByTestId('examples-gonna').click();
  await expect(message).toHaveCount(0);
  await expect(page.getByTestId('print-bar')).toHaveCount(0);
  await expect(page.getByTestId('print-open')).toBeVisible();
  expect(errors).toEqual([]);
});
