import { expect, test, type Page } from '@playwright/test';
import { anchors, boot, frames, Pen, state, type Pt } from './helpers';

/**
 * The mirror with the core for real (M3-T15): a new project has it on; a line drawn with the pen
 * on the right half goes into the document on the left half and is seen on both; off, only the
 * line on the left is there; on again, both; every tap on the switch of Linee is one undo step.
 */

const hoverIs = async (page: Page, pen: Pen, p: Pt): Promise<string> => {
  await pen.hover(p);
  return (await state(page)).interaction.hover;
};

/** One tap on the switch "Specchio" of the Linee mode. */
async function mirror(page: Page, on: boolean): Promise<void> {
  await page.getByTestId('mirror-switch').click();
  await expect.poll(async () => (await state(page)).lines.symmetry).toBe(on);
  await expect(page.getByTestId('mirror-switch')).toHaveAttribute('aria-checked', String(on));
}

test('with the mirror a line drawn on the right is the left one, seen on both halves', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&ripresa=no');
  expect((await state(page)).lines.symmetry, 'a new project has the mirror on').toBe(true);
  await expect(page.getByTestId('mirror-switch'), 'the switch is in Linee only').toHaveCount(0);
  await page.getByTestId('mode-lines').click();
  await expect.poll(async () => (await state(page)).interaction.mode).toBe('lines');
  await expect(page.getByTestId('mirror-switch')).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByTestId('mirror-help')).toHaveText("Traccia metà capo: l'altra metà segue da sola.");
  const a = await anchors(page);
  const pen = new Pen(await page.context().newCDPSession(page), page);
  // The middle of the body on screen, and the mirror image of a point through it.
  const axis = a.neckFront!.x;
  const flip = (p: Pt): Pt => ({ x: 2 * axis - p.x, y: p.y });

  // From the right shoulder to the waist under the right bust point, as file.spec draws on the left.
  const from = { x: (a.neckSideR!.x + a.shoulderR!.x) / 2, y: (a.neckSideR!.y + a.shoulderR!.y) / 2 };
  const to = { x: a.bustApexR!.x, y: a.waistFront!.y };
  const seen = await pen.stroke(from, to);
  // The chip names the line of the left half: the shoulder and the waist are snapped through the mirror.
  expect(seen[0], 'snap at the start').toMatch(/shoulderLineL|landmark/);
  expect(seen.at(-1), 'snap at the end').toBe('refLine:waist');
  let s = await state(page);
  expect(s.lines.curves).toHaveLength(1);
  expect(s.history.undoLabel).toEqual({ type: 'drawLine' });

  // A point of the line on the right (the reflection), found where the core says it is.
  let right: Pt | null = null;
  for (let t = 0.3; t <= 0.7 && right === null; t += 0.05) {
    for (const off of [0, -4, 4, -8, 8]) {
      const p = { x: from.x + (to.x - from.x) * t + off, y: from.y + (to.y - from.y) * t };
      if ((await hoverIs(page, pen, p)) === 'curve') {
        right = p;
        break;
      }
    }
  }
  expect(right, 'the line is seen on the right').not.toBeNull();
  const left = flip(right!);
  expect(await hoverIs(page, pen, left), 'and on the left, where it is').toBe('curve');

  // Off: only the line of the document, on the left.
  await mirror(page, false);
  expect(await hoverIs(page, pen, right!), 'off: nothing on the right').not.toBe('curve');
  expect(await hoverIs(page, pen, left), 'off: the line on the left').toBe('curve');
  s = await state(page);
  expect(s.history.undoLabel).toEqual({ type: 'setSymmetry' });
  await expect(page.getByTestId('mirror-help')).toHaveText('Spento: tracci le due metà separatamente.');

  // On again: both.
  await mirror(page, true);
  expect(await hoverIs(page, pen, right!)).toBe('curve');
  expect(await hoverIs(page, pen, left)).toBe('curve');

  // Undo: off, then on, then no line; one step each.
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await state(page)).lines.symmetry).toBe(false);
  expect(await hoverIs(page, pen, right!)).not.toBe('curve');
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await state(page)).lines.symmetry).toBe(true);
  await page.getByTestId('undo').click();
  await expect.poll(async () => (await state(page)).lines.curves.length).toBe(0);
  expect((await state(page)).lines.symmetry).toBe(true);
  await frames(page);
  expect(errors).toEqual([]);
});
