import { expect, test, type Page } from '@playwright/test';
import type { UiUpdate } from '../src/generated';
import { CENTRE_BACK, CENTRE_FRONT } from '../src/generated';
import { boot, dispatch } from './helpers';

/**
 * Trousers whose back has its stretch of the centre front on the fold, as a new piece has it (D157): refused (`notOnFold`), with
 * «Cuci il centro» beside the sentence. A tap makes the piece valid; one Annulla takes it back.
 */

interface Hook {
  state(): Pick<UiUpdate, 'pattern' | 'history' | 'guide'>;
}

const pieces = async (page: Page) =>
  (await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state())).pattern?.pieces ?? [];
const refused = async (page: Page) => (await pieces(page)).filter((p) => p.refused?.type === 'notOnFold');

test('a refused centre under the crotch is sewn with one button and one Annulla takes it back', async ({ page }, info) => {
  test.setTimeout(120_000);
  const errors = await boot(page, 'e2e=1&ripresa=no&esempio=pantaloni');
  await page.getByTestId('mode-pattern').click();
  await expect.poll(async () => (await pieces(page)).filter((p) => !p.stale && p.outline.count > 2).length, { timeout: 30_000 }).toBe(2);
  // The back: the fork is ahead of the crotch point, so a stretch of its seam runs along the centre front.
  const back = (await pieces(page))[1]!;
  // The default of a new piece: no setting, so the fold.
  await dispatch(page, { type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece: back.id, curve: CENTRE_FRONT }, kind: null }, gesture: 9001 });
  await dispatch(page, { type: 'endGesture', gesture: 9001 });
  await expect.poll(async () => (await refused(page)).map((p) => p.id), { timeout: 30_000 }).toEqual([back.id]);

  // One sentence and one button on the screen: in the "Manca" line.
  const buttons = page.locator('[data-testid^="sew-centre-"]');
  const sentences = page.getByText('Scegli Cucitura');
  await expect(page.getByTestId('ready-line')).toContainText('Manca');
  await page.getByTestId('worn-switch').click();
  await expect(page.getByTestId('worn-note')).toBeVisible({ timeout: 30_000 });
  await expect(page.getByTestId('sew-centre-ready')).toBeVisible();
  await expect(buttons).toHaveCount(1);
  await expect(sentences).toHaveCount(1);
  await expect(page.getByTestId('pattern-status')).toHaveText('Dietro: il centro è sulla piega');
  // With the print bar open, in the print bar.
  await page.getByTestId('print-open').click();
  await expect(page.getByTestId('sew-centre-print')).toBeVisible();
  await expect(buttons).toHaveCount(1);
  await expect(sentences).toHaveCount(1);
  await expect(page.getByTestId('ready-line')).toHaveText('Manca: Dietro – il centro è sulla piega');
  await info.attach('refused', { body: await page.screenshot({ path: info.outputPath('refused.png') }), contentType: 'image/png' });
  await page.getByTestId('print-close').click();
  // Outside the Cartamodello, under "Addosso".
  await page.getByTestId('mode-body').click();
  await expect(page.getByTestId('sew-centre-worn')).toBeVisible();
  await expect(buttons).toHaveCount(1);
  await page.getByTestId('mode-pattern').click();

  await page.getByTestId('sew-centre-ready').click();
  await expect.poll(async () => (await refused(page)).length, { timeout: 30_000 }).toBe(0);
  await expect(page.locator('[data-testid^="sew-centre-"]')).toHaveCount(0);
  await expect(page.getByTestId('ready-line')).toHaveAttribute('data-tone', 'ok', { timeout: 30_000 });
  await info.attach('sewn', { body: await page.screenshot({ path: info.outputPath('sewn.png') }), contentType: 'image/png' });

  await page.getByTestId('undo').click();
  await expect.poll(async () => (await refused(page)).map((p) => p.id), { timeout: 30_000 }).toEqual([back.id]);
  expect(errors).toEqual([]);
});

test('two centres on the fold: one button sews both, one Annulla gives both back', async ({ page }) => {
  test.setTimeout(120_000);
  const errors = await boot(page, 'e2e=1&ripresa=no&esempio=pantaloni');
  await page.getByTestId('mode-pattern').click();
  await expect.poll(async () => (await pieces(page)).filter((p) => !p.stale && p.outline.count > 2).length, { timeout: 30_000 }).toBe(2);
  const back = (await pieces(page))[1]!;
  const kinds = async () => {
    const edges = (await pieces(page))[1]!.edges.filter((e) => e.centre !== null);
    return [CENTRE_FRONT, CENTRE_BACK].map((c) => edges.find((e) => e.centre === c)?.kind);
  };
  for (const [k, curve] of [CENTRE_FRONT, CENTRE_BACK].entries()) {
    await dispatch(page, { type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece: back.id, curve }, kind: 'fold' }, gesture: 9101 + k });
  }
  // The first of the two is refused by itself: the second may still be on its way.
  await expect.poll(kinds, { timeout: 30_000 }).toEqual(['fold', 'fold']);
  await expect.poll(async () => (await refused(page)).map((p) => p.id), { timeout: 30_000 }).toEqual([back.id]);
  await page.getByTestId('sew-centre-ready').click();
  await expect.poll(async () => (await refused(page)).length, { timeout: 30_000 }).toBe(0);
  expect(await kinds()).toEqual(['centreSeam', 'centreSeam']);
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await refused(page)).map((p) => p.id), { timeout: 30_000 }).toEqual([back.id]);
  expect(await kinds()).toEqual(['fold', 'fold']);
  expect(errors).toEqual([]);
});
