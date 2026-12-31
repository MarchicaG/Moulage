import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import type { Command, UiUpdate } from '../src/generated';
import { CENTRE_BACK } from '../src/generated';
import { anchors, boot, dispatch, frames, touch, type Pt } from './helpers';

/**
 * The elastic (M11, T8), with the core for real: one tap on a waist takes the zip off and the wearer steps in, the
 * width is dragged, the garment goes on the body with its gathers; the end of a sleeve; and from an empty project to a
 * pull-on skirt and its PDF, in as few strokes as there are.
 */

interface Hook {
  state(): UiUpdate;
}

const state = (page: Page): Promise<UiUpdate> => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state());
const golden = (name: string): string => readFileSync(new URL(`../../../tests/golden/${name}/project.json`, import.meta.url), 'utf8');
const WIDE = { name: 'desktop', viewport: { width: 1440, height: 900 }, hasTouch: false };
const PHONE = { name: 'phone', viewport: { width: 390, height: 844 }, hasTouch: true };
/** Lines of `gonna-guidata` and of `corpetto-manica-lunga` are read from the core: the waist, the end of the sleeve. */
const waistOf = async (page: Page): Promise<number> => (await state(page)).pattern!.waist![0]!;

async function open(page: Page, name: string, lang: 'it' | 'en'): Promise<string[]> {
  const errors = await boot(page, `e2e=1&ripresa=no&lang=${lang}`);
  await dispatch(page, { type: 'openExample', json: golden(name) });
  await page.getByTestId('mode-pattern').click();
  await expect.poll(async () => (await state(page)).pattern?.pieces.filter((p) => !p.stale && p.outline.count > 2).length ?? 0, { timeout: 30_000 }).toBeGreaterThan(1);
  await frames(page, 8);
  return errors;
}

async function select(page: Page, curve: number): Promise<void> {
  const piece = (await state(page)).pattern!.pieces.find((p) => p.edges.some((e) => e.curve === curve))!.id;
  for (const phase of ['down', 'up'] as const) await dispatch(page, { type: 'patternPointer', phase, gesture: 9001, atMm: [0, 0], target: { type: 'edge', piece, curve } } as Command);
  await frames(page, 6);
}

/** The slider dragged with the mouse from its value to `mm`. */
async function drag(page: Page, mm: number): Promise<void> {
  const slider = page.getByTestId('elastic-slider');
  const [b, value, min, max] = [(await slider.boundingBox())!, Number(await slider.inputValue()), Number(await slider.getAttribute('min')), Number(await slider.getAttribute('max'))];
  const x = (v: number) => b.x + 8 + ((b.width - 16) * (v - min)) / (max - min);
  await page.mouse.move(x(value), b.y + b.height / 2);
  await page.mouse.down();
  for (let i = 1; i <= 8; i++) {
    await page.mouse.move(x(value + ((mm - value) * i) / 8), b.y + b.height / 2);
    await frames(page, 1);
  }
  await page.mouse.up();
  await frames(page, 4);
}

const SAYS = {
  it: {
    before: 'Vita con elastico: si infila, senza cerniera. Toglie la cerniera dal cartamodello. «Annulla» rimette tutto.',
    after: /^La vita si apre a \d+ cm per far passare i fianchi; l’elastico la riporta a \d+\.( Le pince puoi toglierle\.)?$/,
    sleeve: /^Fondo con elastico: si apre per la mano, poi stringe la manica\./,
    band: 'Una fascia dritta cucita sulla vita. Prende il posto dell’elastico.',
  },
  en: {
    before: 'Elastic waist: you step into it, with no zip. Takes the zip off the pattern. “Undo” puts everything back.',
    after: /^The waist opens to \d+ cm to let the hips through; the elastic brings it back to \d+\.( You can delete the darts\.)?$/,
    sleeve: /^Elastic hem: it opens for the hand, then draws the sleeve in\./,
    band: 'A straight strip sewn to the waist. It takes the place of the elastic.',
  },
};

for (const { name, ...use } of [WIDE, PHONE]) {
  test.describe(`on a ${name}`, () => {
    test.use(use);
    for (const lang of ['it', 'en'] as const) {
      test(`one tap on a waist with a zip, its width, and back (${lang})`, async ({ page }) => {
        test.setTimeout(120_000);
        const errors = await open(page, 'gonna-guidata', lang);
        const zips = async () => (await state(page)).pattern?.closures?.length ?? 0;
        await dispatch(page, { type: 'setZip', curve: CENTRE_BACK, on: true, gesture: 9000 });
        await dispatch(page, { type: 'endGesture', gesture: 9000 });
        await expect.poll(zips).toBe(1);
        await select(page, await waistOf(page));
        const [chip, help] = [page.getByTestId('elastic-switch'), page.getByTestId('elastic-help')];
        await expect(chip).toHaveAttribute('aria-checked', 'false');
        await expect(help).toHaveText(SAYS[lang].before);
        await expect(help).toBeInViewport();
        await page.screenshot({ path: `test-results/elastic-${name}-${lang}-1.png` });

        await chip.click();
        await expect(chip).toHaveAttribute('aria-checked', 'true');
        await expect(help).toHaveText(SAYS[lang].after);
        await expect(page.getByTestId('elastic-height')).toHaveText('25 mm');
        await expect(page.locator('[data-testid^="table-extra-casing-"]')).not.toHaveCount(0);
        await expect.poll(zips).toBe(0);
        await expect.poll(async () => (await state(page)).pattern?.entry).toMatchObject({ verdict: 'yes', way: 'feet' });
        // It goes on the body at once.
        await expect.poll(async () => (await state(page)).drape?.state.type, { timeout: 60_000 }).toMatch(/falling|still/);
        await page.waitForTimeout(1500);
        await page.screenshot({ path: `test-results/elastic-${name}-${lang}-2.png` });

        await drag(page, 40);
        const width = async () => (await state(page)).pattern?.elastics?.map((e) => e.widthMm) ?? [];
        expect((await width())[0]).toBeGreaterThan(25);
        // The waistband says that it would take its place, and it does in one step.
        await page.getByTestId('edge-more').click();
        await page.getByTestId('band-switch').focus();
        await expect(page.getByTestId('band-help')).toHaveText(SAYS[lang].band);
        await page.getByTestId('band-switch').click();
        await expect.poll(async () => (await state(page)).pattern?.bands?.map((b) => b.problem)).toEqual([null]);
        expect((await state(page)).pattern?.elastics ?? []).toEqual([]);

        // One step each: the waistband, the drag, the tap with the zip it took.
        await page.getByTestId('undo').click();
        await expect.poll(width).not.toEqual([]);
        expect((await width())[0]).toBeGreaterThan(25);
        await page.getByTestId('undo').click();
        await expect.poll(width).toEqual([25]);
        await page.getByTestId('undo').click();
        await expect.poll(zips).toBe(1);
        expect(await width()).toEqual([]);
        expect(errors).toEqual([]);
      });
    }

    test(`the end of a sleeve: beside the cuff, one for the other (${name === 'phone' ? 'en' : 'it'})`, async ({ page }) => {
      const lang = name === 'phone' ? 'en' : 'it';
      const errors = await open(page, 'corpetto-manica-lunga', lang);
      await expect.poll(async () => (await state(page)).pattern?.cuffable?.length ?? 0).toBeGreaterThan(0);
      await select(page, (await state(page)).pattern!.cuffable![0]!);
      const [elastic, cuff] = [page.getByTestId('elastic-switch'), page.getByTestId('cuff-switch')];
      await elastic.focus();
      await expect(page.getByTestId('elastic-help')).toHaveText(SAYS[lang].sleeve);
      await elastic.click();
      await expect.poll(async () => (await state(page)).pattern?.elastics?.map((e) => [e.at, e.problem])).toEqual([['sleeve', null]]);
      await expect(page.locator('[data-testid^="table-extra-casing-"]')).toHaveCount(0);
      if ((await cuff.count()) === 0) await page.getByTestId('edge-more').click();
      await cuff.click();
      await expect.poll(async () => (await state(page)).pattern?.cuffs?.map((c) => c.problem)).toEqual([null]);
      expect((await state(page)).pattern?.elastics ?? []).toEqual([]);
      await page.getByTestId('undo').click();
      await expect.poll(async () => (await state(page)).pattern?.elastics?.length).toBe(1);
      expect(errors).toEqual([]);
    });
  });
}

/** The ready line of a skirt sewn shut: the zip, or the elastic beside it. */
for (const lang of ['it', 'en'] as const) {
  test(`a skirt nobody gets into takes elastic beside the zip (${lang})`, async ({ page }) => {
    await page.setViewportSize(WIDE.viewport);
    const errors = await open(page, 'gonna-guidata', lang);
    const piece = (await state(page)).pattern!.pieces.find((p) => p.edges.some((e) => e.curve === CENTRE_BACK))!.id;
    await dispatch(page, { type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece, curve: CENTRE_BACK }, kind: 'fold' }, gesture: 9101 } as Command);
    await dispatch(page, { type: 'endGesture', gesture: 9101 });
    await expect.poll(async () => (await state(page)).pattern?.entry?.verdict, { timeout: 15_000 }).toBe('no');
    const button = page.getByTestId('ready-elastic');
    await expect(button).toHaveText(lang === 'en' ? 'Or put elastic here' : 'Oppure metti l’elastico');
    await expect(page.getByTestId('ready-zip')).toBeVisible();
    await page.screenshot({ path: `test-results/elastic-remedy-${lang}.png` });
    await button.click();
    await expect.poll(async () => (await state(page)).pattern?.entry?.verdict).toBe('yes');
    await expect(button).toHaveCount(0);
    // Its row is there, with what it did.
    await expect(page.getByTestId('elastic-help')).toHaveText(SAYS[lang].after);
    expect(errors).toEqual([]);
  });
}

/** The end of the legs, and half a garment: nothing opens where there is room already, and no waist is known without Mirror. */
for (const [lang, use] of [['it', WIDE], ['en', PHONE]] as const) {
  test.describe(`legs and half a skirt (${lang})`, () => {
    test.use({ viewport: use.viewport, hasTouch: use.hasTouch });
    test('a leg wide enough opens nothing, and it is said', async ({ page }) => {
      const errors = await open(page, 'pantaloni', lang);
      const hems = (await state(page)).pattern!.pieces.flatMap((p) => p.edges.filter((e) => e.hem).map((e) => e.curve));
      await select(page, hems[0]!);
      const chip = page.getByTestId('elastic-switch');
      if ((await chip.count()) === 0) await page.getByTestId('edge-more').click();
      await chip.click();
      await expect.poll(async () => (await state(page)).pattern?.elastics?.map((e) => [e.at, e.problem])).toEqual([['leg', null]]);
      const own = (await state(page)).pattern!.elastics![0]!;
      const [ring, worn] = [own.ringMm, own.wornMm].map((mm) => Math.round(mm / 10));
      const said = page.getByTestId('elastic-help');
      if (ring === worn) await expect(said).toContainText(lang === 'it' ? 'non arriccia niente' : 'gathers nothing');
      else await expect(said).toContainText(`${worn}.`);
      console.log(`leg: ${own.ringMm} from ${own.wornMm}`);
      await page.screenshot({ path: `test-results/elastic-leg-${lang}.png` });
      expect(errors).toEqual([]);
    });

    // The lines of `gonna` run a hair past the centre, so the core would refuse Mirror: it is not offered, and the words say what to do.
    test('half a skirt across the centre says what to do, and offers neither Mirror nor a waistband', async ({ page }) => {
      const errors = await open(page, 'gonna', lang);
      const top = (await state(page)).pattern!.pieces[0]!.edges.find((e) => e.kind === 'free' && !e.hem)!.curve;
      await select(page, top);
      await expect(page.getByTestId('half-help')).toBeInViewport();
      await expect(page.getByTestId('half-help')).toContainText(lang === 'it' ? 'Traccia anche l’altra metà' : 'Draw the other half too');
      await expect(page.getByTestId('half-mirror')).toHaveCount(0);
      await expect(page.getByTestId('band-switch')).toHaveCount(0);
      await page.screenshot({ path: `test-results/elastic-half-${lang}.png` });
      expect(errors).toEqual([]);
    });
  });
}

/** From nothing to a pull-on skirt and its PDF: every stroke a person makes is counted, none is sent to the core. */
for (const { name, ...use } of [WIDE, PHONE]) {
  test.describe(`from an empty project, on a ${name}`, () => {
    test.use(use);
    test('a pull-on skirt and its PDF, in English', async ({ page }) => {
      test.setTimeout(180_000);
      const phone = name === 'phone';
      const errors = await boot(page, 'e2e=1&lang=en');
      let strokes = 0;
      const press = async (testid: string) => {
        strokes++;
        await (phone ? page.getByTestId(testid).tap() : page.getByTestId(testid).click());
        await frames(page, 4);
      };
      const cdp = phone ? await page.context().newCDPSession(page) : null;
      const tap = async (at: Pt) => {
        strokes++;
        if (cdp === null) await page.mouse.click(at.x, at.y);
        else {
          await touch(cdp, 'touchStart', [{ id: 1, ...at }]);
          await frames(page, 3);
          await touch(cdp, 'touchEnd', []);
        }
        await frames(page, 4);
      };
      const view = async (side: string) => {
        if (phone) await press('more');
        await press(`view-${side}`);
        await frames(page, 6);
      };
      /** A line of the body under the pointer, or under the finger, is traced with its chip. */
      const trace = async (places: Pt[], ref: string) => {
        if (phone) await tap(places[0]!);
        else
          for (const p of places) {
            await page.mouse.move(p.x, p.y);
            await frames(page, 3);
            if ((await state(page)).interaction?.referenceUnderPointer === ref) break;
          }
        await press('trace-chip');
      };
      const pieces = async () => (await state(page)).pieces?.pieces.length ?? 0;

      await press('guide-alone');
      await press('mode-lines');
      const a = await anchors(page);
      const [waist, crotch] = [a.waistFront!, a.crotch!];
      const x = waist.x + (a.waistSideL!.x - waist.x) * 0.6;
      await trace([{ x, y: waist.y }], 'waist');
      await trace([0.72, 0.7, 0.74, 0.68, 0.76].map((k) => ({ x, y: waist.y + (crotch.y - waist.y) * k })), 'hips');
      await view('left');
      const l = await anchors(page);
      await trace([0, -3, 3, -6, 6].map((dx) => ({ x: l.crotch!.x + dx, y: l.crotch!.y + (l.crotch!.y - l.waistSideL!.y) * 0.4 })), 'sideL');
      await press('mode-pieces');
      await view('front');
      const f = await anchors(page);
      await tap({ x: (f.waistFront!.x + f.waistSideL!.x) / 2, y: f.waistFront!.y + (f.crotch!.y - f.waistFront!.y) * 0.36 });
      await expect.poll(pieces).toBe(1);
      await view('back');
      const b = await anchors(page);
      await tap({ x: (b.waistBack!.x + b.waistSideR!.x) / 2, y: b.waistBack!.y + (b.crotch!.y - b.waistBack!.y) * 0.36 });
      await expect.poll(pieces).toBe(2);

      await press('mode-pattern');
      /** Where the middle of something comes to rest: the table is laid out again after each step. */
      const rest = async (testid: string): Promise<Pt> => {
        await expect(page.getByTestId(testid)).toBeAttached({ timeout: 30_000 });
        let r = (await page.getByTestId(testid).boundingBox())!;
        for (let same = 0; same < 5; ) {
          await frames(page, 4);
          const now = (await page.getByTestId(testid).boundingBox())!;
          same = Math.abs(now.x - r.x) + Math.abs(now.y - r.y) < 0.5 ? same + 1 : 0;
          r = now;
        }
        return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
      };
      const first = (await state(page)).pieces!.pieces[0]!.id;
      const hem = await rest(`hem-handle-${first}`);
      strokes++;
      const drop = async () => Math.max(0, ...((await state(page)).lines?.curves.map((c) => c.dropMm) ?? []));
      if (cdp === null) {
        await page.mouse.move(hem.x, hem.y);
        await page.mouse.down();
      } else await touch(cdp, 'touchStart', [{ id: 1, ...hem }]);
      for (let k = 1; k <= 120 && (await drop()) < 350; k++) {
        const to = { x: hem.x, y: hem.y + 4 * k };
        await (cdp === null ? page.mouse.move(to.x, to.y) : touch(cdp, 'touchMove', [{ id: 1, ...to }]));
        await frames(page, 1);
      }
      await (cdp === null ? page.mouse.up() : touch(cdp, 'touchEnd', []));
      const edges = (await state(page)).pattern!.pieces.find((p) => p.id === first)!.edges;
      await tap(await rest(`edge-${first}-${edges.findIndex((e) => e.kind === 'free' && !e.hem)}`));
      await page.screenshot({ path: `test-results/elastic-walk-${name}-1.png` });
      await press('elastic-switch');
      await expect(page.getByTestId('elastic-help')).toHaveText(SAYS.en.after);
      await expect.poll(async () => (await state(page)).pattern?.entry).toMatchObject({ verdict: 'yes', way: 'feet' });
      await page.waitForTimeout(3000);
      await page.screenshot({ path: `test-results/elastic-walk-${name}-2.png` });
      await press('print-open');
      await expect.poll(async () => (await state(page)).pattern?.pages?.sheets.length ?? 0, { timeout: 30_000 }).toBeGreaterThan(0);
      strokes++;
      const [download] = await Promise.all([page.waitForEvent('download'), page.getByTestId('print-download').click()]);
      const to = `test-results/pull-on-skirt-${name}.pdf`;
      await download.saveAs(to);
      expect(readFileSync(to).toString('latin1').startsWith('%PDF-')).toBe(true);
      console.log(`strokes on a ${name}: ${strokes}`);
      expect(strokes).toBeLessThanOrEqual(phone ? 25 : 20);
      expect(errors).toEqual([]);
    });
  });
}
