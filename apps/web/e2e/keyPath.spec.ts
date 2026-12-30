import { expect, test, type Page } from '@playwright/test';
import type { InteractionView, LinesView, PatternView } from '../src/generated';
import { boot, bootGolden, unfold } from './helpers';

/** What a tap on the body or on the table does, with the keyboard alone: the lists that show when they have the focus. */

const core = (page: Page) =>
  page.evaluate(() => (window as unknown as { __mouE2E: { state(): { pattern?: PatternView; lines: LinesView; interaction: InteractionView } } }).__mouE2E.state());

test('un bordo si sceglie dalla lista e le sue scelte vengono dopo, col fuoco che resta', async ({ page }) => {
  await bootGolden(page, 'gonna-guidata');
  await page.getByTestId('mode-pattern').click();
  const list = page.getByTestId('edge-list');
  await expect(list).toBeAttached();
  // A whole garment without buttons: only there a hem takes a flounce.
  const hems = (await core(page)).pattern!.pieces.flatMap((p) => p.edges.filter((e) => e.hem).map((e) => ({ at: `${p.id} ${e.curve}`, mm: e.lenMm })));
  const hem = hems.sort((a, b) => b.mm - a.mm)[0]!.at;
  await list.focus();
  await list.selectOption(hem);
  await expect.poll(async () => (await core(page)).interaction.selection).toMatchObject({ type: 'edge', curve: Number(hem.split(' ')[1]) });
  await expect(list).toBeFocused();
  const flounce = page.getByTestId('flounce-switch');
  await unfold(page, 'flounce-switch');
  await expect(flounce).toBeEnabled();
  await flounce.focus();
  await expect(flounce).toHaveAccessibleDescription(/.+/);
  await page.keyboard.press('Space');
  await expect.poll(async () => (await core(page)).pattern?.flounces?.length ?? 0).toBe(1);
  await expect(flounce).toBeFocused();
  const depth = (await core(page)).pattern!.flounces![0]!.depthMm;
  await page.getByTestId('flounce-slider-depth').focus();
  await page.keyboard.press('ArrowRight');
  await expect.poll(async () => (await core(page)).pattern?.flounces?.[0]?.depthMm).toBeGreaterThan(depth);
});

test('una linea del corpo si ricalca dalla lista, in un passo', async ({ page }) => {
  await boot(page);
  await page.getByTestId('mode-lines').click();
  const list = page.getByTestId('reference-list');
  await list.focus();
  await list.selectOption('wristL');
  await page.keyboard.press('Tab');
  await expect(page.getByTestId('reference-trace')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect.poll(async () => (await core(page)).lines.curves.filter((c) => c.closed).length).toBe(1);
  await expect(list).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(page.getByTestId('drawn-list')).toHaveValue(String((await core(page)).lines.curves[0]!.id));
});
