import { expect, test } from '@playwright/test';
import { MAX_ACTIONS, SIZE, MAX_PHRASES, MAX_SECONDS, walkFirstGarment } from './firstGarmentPath';

/**
 * The first garment as a beginner does it (M5-T04, criterion 2 of the plan): the path and the points where it touches
 * the body are declared in `firstGarmentPath.ts`; here the budgets are judged.
 */
for (const size of [SIZE, 50]) {
  test(`first garment at size ${size}: from an empty memory to the PDF of the skirt, following only the strip`, async ({ page }) => {
    test.setTimeout(120_000);
    const walk = await walkFirstGarment(page, undefined, size);
    console.log(`first garment ${size}: ${walk.actions} actions, ${walk.phrases} phrases, ${walk.seconds.toFixed(1)} s, ${walk.pdfPages} PDF pages`);
    expect(walk.actions).toBeLessThanOrEqual(MAX_ACTIONS);
    expect(walk.phrases).toBeLessThanOrEqual(MAX_PHRASES);
    expect(walk.seconds).toBeLessThan(MAX_SECONDS);
    expect(walk.errors).toEqual([]);
  });
}
