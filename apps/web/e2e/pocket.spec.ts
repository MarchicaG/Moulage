import { expect, test, type Page } from '@playwright/test';
import { CENTRE_FRONT } from '../src/generated/constants';
import type { InteractionView, PatternView } from '../src/generated';
import { bootGolden, dispatch, frames, unfold } from './helpers';

/** The pocket in the side seam (M8), with the core for real: offered on the side seam, put, taken away, undone. */

interface Hook {
  state(): { pattern?: PatternView; interaction: InteractionView };
}

const core = (page: Page) => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state());
const bags = '[data-testid^="table-extra-pocket-"]';

async function openTable(page: Page, golden: string): Promise<string[]> {
  const errors = await bootGolden(page, golden);
  await page.getByTestId('mode-pattern').click();
  await expect.poll(async () => (await core(page)).pattern?.seams.length ?? 0, { timeout: 30_000 }).toBeGreaterThan(0);
  await frames(page, 8);
  return errors;
}

/** Selects the seams one by one until the core offers a pocket: the side seam. */
async function selectSide(page: Page): Promise<void> {
  const { pattern } = await core(page);
  const curves = new Set(pattern!.seams.flatMap((s) => s.sides.map((side) => pattern!.pieces.find((p) => p.id === side.piece)!.edges[side.edge]!.curve)));
  // The centres of the body are no lines to select.
  for (const id of [...curves].filter((c) => c < CENTRE_FRONT)) {
    await dispatch(page, { type: 'selectCurve', id });
    await frames(page, 4);
    if ((await core(page)).interaction.pocket !== undefined) return;
  }
  throw new Error('no side seam takes a pocket');
}

async function putAndUndo(page: Page, golden: string, shot: string): Promise<void> {
  const errors = await openTable(page, golden);
  await expect(page.getByTestId('pocket-row')).toHaveCount(0);
  await selectSide(page);
  const chip = page.getByTestId('pocket-switch');
  await unfold(page, 'pocket-switch');
  await chip.focus();
  await expect(chip).toHaveAttribute('aria-checked', 'false');
  await expect(page.getByTestId('pocket-help')).toContainText('Sta dentro il capo: addosso non si vede.');
  await chip.click();
  await expect(chip).toHaveAttribute('aria-checked', 'true');
  await expect(page.locator(bags)).not.toHaveCount(0);
  await expect(page.locator('[data-testid^="pocket-"].pt-pocket')).not.toHaveCount(0);
  // On a phone the whole table may be too small for any letter.
  if (!shot.endsWith('390')) await expect(page.locator('[data-testid^="seam-label-pocket-"]')).not.toHaveCount(0);
  await frames(page, 8);
  await page.screenshot({ path: `test-results/pocket-${shot}.png` });
  await page.getByTestId('undo').click();
  await expect(page.locator(bags)).toHaveCount(0);
  await expect(page.locator('.pt-pocket')).toHaveCount(0);
  expect(errors).toEqual([]);
}

for (const golden of ['gonna-piega', 'pantaloni', 'abito']) {
  test.describe(golden, () => {
    test.use({ viewport: { width: 1280, height: 800 } });
    test('one tap puts the pocket, one Annulla takes it away', async ({ page }) => putAndUndo(page, golden, `${golden}-1280`));
  });
  test.describe(`${golden} on a phone`, () => {
    test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });
    test('the same', async ({ page }) => putAndUndo(page, golden, `${golden}-390`));
  });
}
