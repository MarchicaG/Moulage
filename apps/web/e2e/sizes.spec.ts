import { expect, test, type Page } from '@playwright/test';
import type { PatternView, PiecesView, SizesView } from '../src/generated';
import { boot, dispatch, frames } from './helpers';

/**
 * The curated table and the sizes (M5-T10), with the core for real: the dress in Cartamodello says
 * ready or what is missing, how much fabric to buy and in which order to sew (with the letters on
 * the table); in Corpo each size has the state the check found, and a change of the garment empties
 * it and it comes back.
 */

interface Hook {
  state(): { pieces?: PiecesView; pattern?: PatternView; sizes?: SizesView };
}

const read = (page: Page) =>
  page.evaluate(() => {
    const s = (window as unknown as { __mouE2E: Hook }).__mouE2E.state();
    return { pieces: s.pieces?.pieces ?? [], pattern: s.pattern ?? null, sizes: s.sizes ?? null };
  });

async function settled(page: Page, table = true): Promise<PatternView> {
  await expect
    .poll(
      async () => {
        const s = await read(page);
        const flat = s.pattern?.pieces ?? [];
        return s.pieces.length > 0 && s.pieces.every((p) => p.status.type === 'ok') && (!table || flat.length === s.pieces.length && flat.every((p) => !p.stale && p.outline.count >= 3));
      },
      { timeout: 30_000 },
    )
    .toBe(true);
  await frames(page, 6);
  return (await read(page)).pattern!;
}

test('dress: ready line, fabric and the order of sewing on the table', async ({ page }) => {
  test.setTimeout(90_000);
  const errors = await boot(page, 'e2e=1&esempio=abito');
  await settled(page, false);
  await page.getByTestId('mode-pattern').click();
  await settled(page);
  const line = page.getByTestId('ready-line');
  await expect(line).toBeVisible();
  // Pronto, or what is missing: never empty, never the wait sentence for long.
  await expect(line).toHaveText(/^(Pronto per la stampa|Manca: .+)$/, { timeout: 30_000 });
  await expect(page.getByTestId('ready-fabric')).toHaveText(/^Ti serve \d+(,\d)? m di tela alta 140 cm, compreso un margine per il lavaggio\.$|non entra nella tela alta 140 cm/, { timeout: 30_000 });
  const pattern = (await read(page)).pattern!;
  expect(pattern.sewing.length).toBeGreaterThan(0);

  await page.getByTestId('ready-sewing-toggle').click();
  const items = page.getByTestId('ready-sewing').locator('li');
  await expect(items).toHaveCount(pattern.sewing.length);
  const texts = await items.allTextContents();
  expect(texts[0]).toMatch(/^(Chiudi|Cuci|Unisci|Il centro|Fai)/);
  // The letters of the list are letters of the seams of the table, and some are written on its edges.
  const known = new Set(pattern.seams.map((s) => String.fromCharCode(65 + (s.label % 26))));
  const cited = new Set(texts.flatMap((t) => [...t.matchAll(/\b([A-Z]{1,2})\b(?= con | e |,|$| arric)/g)].map((m) => m[1]!)).filter((l) => l !== 'A' || /pince A|A con A/.test(texts.join(' '))));
  expect(cited.size).toBeGreaterThan(0);
  for (const l of cited) expect(known.has(l), `letter ${l}`).toBe(true);
  const onTable = new Set(await page.locator('[data-testid^="seam-label-"]').allTextContents());
  expect([...cited].some((l) => onTable.has(l)), `a letter of the list on the table: ${[...cited]} / ${[...onTable]}`).toBe(true);

  // Over the table, not on it: the line ends where the table starts.
  const a = (await page.getByTestId('ready').boundingBox())!;
  const b = (await page.getByTestId('pattern-table').boundingBox())!;
  expect(a.y + a.height).toBeLessThanOrEqual(b.y + 1);
  expect(errors).toEqual([]);
});

test('Corpo: every size has its state after the check; a change empties it and it comes back', async ({ page }) => {
  test.setTimeout(120_000);
  const errors = await boot(page, 'e2e=1&esempio=abito');
  await settled(page, false);
  await page.getByTestId('mode-body').click();
  const chips = page.getByTestId('sizes').locator('button');
  const count = await chips.count();
  expect(count).toBe(9);
  await expect.poll(async () => (await read(page)).sizes?.checks.length ?? 0, { timeout: 60_000 }).toBe(9);
  const first = (await read(page)).sizes!;
  expect(first.running).toBe(false);
  for (const c of first.checks) {
    const mark = await page.getByTestId(`size-${c.size}`).getAttribute('data-mark');
    expect(mark, `size ${c.size}`).toBe(c.state);
  }

  // A change to the garment (the ease) empties the result; the panel asks again.
  await dispatch(page, { type: 'edit', edit: { type: 'setEase', mm: 8 }, gesture: null });
  await expect.poll(async () => (await read(page)).sizes?.checks.length ?? 0, { timeout: 5000 }).toBeLessThan(9);
  await expect.poll(async () => (await read(page)).sizes?.checks.length ?? 0, { timeout: 60_000 }).toBe(9);
  await expect(page.getByTestId('sizes').locator('[data-mark="wait"]')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('Stampa: the dress at 42, 44 and 46 on the same sheets; a size that does not hold cannot be chosen', async ({ page }) => {
  test.setTimeout(100_000);
  const errors = await boot(page, 'e2e=1&esempio=abito');
  await settled(page, false);
  await page.getByTestId('mode-pattern').click();
  await settled(page);
  await page.getByTestId('print-open').click();
  await page.getByTestId('print-paper-a0').click();
  // By default no other size: the sheets are counted as before, the current size is in and stays.
  await expect(page.getByTestId('print-sheets')).toHaveText(/Serv/);
  const size = (await page.evaluate(() => (window as unknown as { __mouE2E: { state(): { avatar?: { size: number | null } } } }).__mouE2E.state().avatar?.size)) ?? 44;
  await expect(page.getByTestId(`print-size-${size}`)).toHaveAttribute('aria-pressed', 'true');
  await page.getByTestId(`print-size-${size}`).click({ force: true });
  await expect(page.getByTestId(`print-size-${size}`)).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('print-size-help')).toContainText('la più grande è continua');

  const others = [42, 44, 46].filter((n) => n !== size).slice(0, 2);
  for (const n of others) await page.getByTestId(`print-size-${n}`).click();
  // Counted as soon as the sizes are checked, before the PDF is made.
  await expect(page.getByTestId('print-cover')).toContainText(/ \d+ pagine in tutto\.$/, { timeout: 60_000 });
  const pages = /(\d+) pagine in tutto/.exec((await page.getByTestId('print-cover').textContent())!)![1];
  await expect(page.getByTestId('print-sheets')).toHaveText(/^Serv/);
  const download = page.waitForEvent('download');
  await page.getByTestId('print-download').click();
  const file = await download;
  const wanted = [size, ...others].sort((a, b) => a - b);
  expect(file.suggestedFilename()).toBe(`cartamodello-${wanted.join('-')}-a0.pdf`);
  const fs = await import('node:fs');
  expect(fs.readFileSync((await file.path())!).subarray(0, 5).toString('latin1')).toBe('%PDF-');
  await expect(page.getByTestId('print-message')).toContainText(new RegExp(`(PDF pronto: ${pages} pagine|PDF scaricato)`), { timeout: 60_000 });
  expect(errors).toEqual([]);
});

test('Stampa: a size the check marks with a warning is not on offer and says why', async ({ page }) => {
  test.setTimeout(100_000);
  const { bodiceWithoutDarts } = await import('./helpers');
  const errors = await boot(page, 'e2e=1');
  await dispatch(page, { type: 'loadDocument', json: bodiceWithoutDarts() });
  await settled(page, false);
  await page.getByTestId('mode-pattern').click();
  await settled(page);
  await page.getByTestId('print-open').click();
  await expect.poll(async () => (await read(page)).sizes?.checks.length ?? 0, { timeout: 40_000 }).toBe(9);
  const bad = (await read(page)).sizes!.checks.filter((c) => c.state !== 'ok');
  expect(bad.length, 'a bodice without darts has sizes that pull').toBeGreaterThan(0);
  const chip = page.getByTestId(`print-size-${bad[0]!.size}`);
  await expect(chip).toHaveAttribute('aria-disabled', 'true');
  const note = await chip.getAttribute('aria-describedby');
  await expect(page.locator(`#${note}`)).toHaveText(new RegExp(`^alla ${bad[0]!.size} `));
  await chip.click({ force: true });
  await expect(chip).toHaveAttribute('aria-pressed', 'false');
  expect(errors).toEqual([]);
});
