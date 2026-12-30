import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import type { Event, UiUpdate } from '../src/generated';
import { CENTRE_FRONT } from '../src/generated';
import { boot, dispatch } from './helpers';

/**
 * The centre on the fold with the core for real (M3-T16): a half bodice traced for the mirror
 * (`crates/mou-core/tests/data/mirrored_bodice.json`, the golden bodice whose centres are the
 * middle line), opened with the mirror on. In Cartamodello the front is cut on the fold: its
 * centre front is an edge of kind `fold` with no margin, its other half is on the table, the
 * pieces section says `fold`, and the PDF says "Tagliare 1 sulla piega".
 */

interface Hook {
  state(): Pick<UiUpdate, 'pieces' | 'pattern' | 'lines'>;
  lastExport(): Event | null;
  takeExport(): number[];
}

const hook = (page: Page): Promise<Pick<UiUpdate, 'pieces' | 'pattern' | 'lines'>> =>
  page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state());

function mirroredBodice(): string {
  return readFileSync(new URL('../../../crates/mou-core/tests/data/mirrored_bodice.json', import.meta.url), 'utf8');
}

test('a half bodice with the mirror: the front on the fold, its other half, "Tagliare 1 sulla piega"', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&ripresa=no');
  await dispatch(page, { type: 'loadDocument', json: mirroredBodice() });
  await expect.poll(async () => (await hook(page)).pieces?.pieces.length ?? 0, { timeout: 20_000 }).toBe(2);
  expect((await hook(page)).lines?.symmetry, 'the document has the mirror on').toBe(true);
  await page.getByTestId('mode-pattern').click();
  await expect
    .poll(
      async () => {
        const p = (await hook(page)).pattern;
        return p !== undefined && p.pieces.length === 2 && p.pieces.every((q) => !q.stale);
      },
      { timeout: 30_000 },
    )
    .toBe(true);
  const s = await hook(page);
  const front = s.pattern!.pieces.find((p) => p.edges.some((e) => e.centre === CENTRE_FRONT))!;
  const fold = front.edges.find((e) => e.kind === 'fold');
  expect(fold, 'the centre front on the fold').toBeDefined();
  expect(fold!.allowanceMm).toBe(0);
  expect(front.unfolded.count, 'the other half on the table').toBeGreaterThan(2);
  expect(front.refused).toBeNull();
  expect(s.pieces!.pieces.find((p) => p.id === front.id)?.cut).toBe('fold');

  await dispatch(page, { type: 'exportPdf', paper: 'a4', title: 'Corpetto a specchio' });
  await expect.poll(async () => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.lastExport()), { timeout: 30_000 }).not.toBeNull();
  const event = (await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.lastExport()))!;
  expect(event.type).toBe('exportReady');
  const bytes = await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.takeExport());
  const text = Buffer.from(bytes).toString('latin1');
  expect(text.startsWith('%PDF-')).toBe(true);
  expect(text).toContain('(Tagliare 1 sulla piega)');
  expect(text).toContain('sulla piega del tessuto');
  expect(errors).toEqual([]);
});
