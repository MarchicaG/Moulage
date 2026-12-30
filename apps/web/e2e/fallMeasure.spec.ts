import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import type { AvatarView, SystemView } from '../src/generated';
import { boot, dispatch, frames } from './helpers';

/**
 * Measurement of the fall in the browser (M4-T16b, D86), not a check: only with
 * `npm run measure:fall` (`MOU_MEASURE_FALL=1`, and `MOU_MEASURE=1` for a build with the hooks: the
 * product has none, M5-T12), headless or with `MOU_E2E_HEADED=1`.
 *
 * The dress of the golden `abito` with its own body, size 44, as the native runner wears it
 * (`loadDocument`; the example "Abito" would go on the body of a new project, size 42), is worn
 * and falls with the core for real, once per configuration: the product (30 substeps with the seams once, speed 2: D86, D100), the
 * same at speed 1 (D94a), and the product with the cloth at 10 mm instead of 15 (M4-T28). Substeps, link passes, speed and step are set through the
 * measurement-only methods of the e2e hook (`measure`), outside the protocol of the UI.
 *
 * Frame time = interval between the timestamps of consecutive `requestAnimationFrame`
 * callbacks (not the time spent in JS), over the frames from the first step to the rest.
 * `sim.solve` comes from the browser's timestamp queries when the adapter has them, one value
 * per distinct GPU reading of a frame that stepped. Each configuration prints one JSON line. On the
 * product configuration it asserts the dress at rest within 5 s of the click and at least 95% of the
 * frames within 17.5 ms (M4 criteria 3 and 4).
 */

test.skip(process.env.MOU_MEASURE_FALL !== '1', 'measurement only with npm run measure:fall');

interface Config {
  name: string;
  substeps: number;
  linkPasses: number;
  speed: number;
  /** The step of the cloth, mm: 15 in the product (D77). */
  stepMm: number;
}

/** The golden dress with its body (size 44), the document `headless --until-still` wears. */
const ABITO = readFileSync(new URL('../../../tests/golden/abito/project.json', import.meta.url), 'utf8');

const CONFIGS: Config[] = [
  { name: 'product: 30x1, speed 2', substeps: 30, linkPasses: 1, speed: 2, stepMm: 15 },
  { name: 'A 30x1, speed 1', substeps: 30, linkPasses: 1, speed: 1, stepMm: 15 },
  { name: '10 mm, 30x1, speed 2', substeps: 30, linkPasses: 1, speed: 2, stepMm: 10 },
];

/** Frames recorded after the rest, so that the GPU readings of the last steps land. */
const AFTER_REST = 30;

interface Recording {
  /** Per animation frame: its timestamp, then `[steps, restAt, serial, solveMs, solvePasses, gpuMs]`. */
  t: number[];
  s: number[][];
  done: boolean;
}

interface Measure {
  drape(substeps: number, linkPasses: number, speed: number): void;
  step(mm: number): void;
  gpuTiming(on: boolean): void;
  sample(out: Float64Array): void;
}

type Hook = { __mouE2E: { measure: Measure; state(): { system?: SystemView; avatar?: AvatarView } }; __fall: Recording };

function stats(values: number[]): { n: number; median: number; p95: number; max: number } {
  const v = [...values].sort((a, b) => a - b);
  const at = (q: number) => v[Math.min(v.length - 1, Math.max(0, Math.ceil(q * v.length) - 1))] ?? NaN;
  const median = v.length % 2 ? at(0.5) : ((v[v.length / 2 - 1] ?? NaN) + (v[v.length / 2] ?? NaN)) / 2;
  const r = (x: number) => Math.round(x * 1000) / 1000;
  return { n: v.length, median: r(median), p95: r(at(0.95)), max: r(v[v.length - 1] ?? NaN) };
}

async function adapter(page: Page): Promise<object> {
  return page.evaluate(async () => {
    const gpu = (navigator as unknown as { gpu: { requestAdapter(): Promise<{ info?: Record<string, unknown>; features: Set<string> } | null> } }).gpu;
    const a = await gpu.requestAdapter();
    const info = a?.info ?? {};
    const system = (window as unknown as Hook).__mouE2E.state().system;
    return {
      vendor: info.vendor,
      architecture: info.architecture,
      description: info.description,
      isFallbackAdapter: info.isFallbackAdapter,
      timestampQuery: a?.features.has('timestamp-query') ?? false,
      core: system ? `${system.adapterName} (${system.backend})` : null,
      userAgent: navigator.userAgent,
    };
  });
}

for (const config of CONFIGS) {
  test(`the dress falls: ${config.name}`, async ({ page }) => {
    test.setTimeout(180_000);
    await boot(page, 'e2e=1');
    await dispatch(page, { type: 'loadDocument', json: ABITO });
    await page.getByTestId('mode-body').click();
    await frames(page, 4);
    const gpu = await adapter(page);
    const avatar = await page.evaluate(() => (window as unknown as Hook).__mouE2E.state().avatar);
    expect(avatar?.size, 'the body of the golden dress').toBe(44);

    await page.evaluate(
      ({ c, after }) => {
        const w = window as unknown as Hook;
        w.__mouE2E.measure.drape(c.substeps, c.linkPasses, c.speed);
        w.__mouE2E.measure.step(c.stepMm);
        w.__mouE2E.measure.gpuTiming(true);
        const rec: Recording = { t: [], s: [], done: false };
        w.__fall = rec;
        const out = new Float64Array(6);
        let left = after;
        const tick = (now: number) => {
          w.__mouE2E.measure.sample(out);
          rec.t.push(now);
          rec.s.push(Array.from(out));
          if ((out[1] ?? -1) >= 0) left -= 1;
          if (left <= 0) {
            rec.done = true;
            return;
          }
          requestAnimationFrame(tick);
        };
        requestAnimationFrame(tick);
      },
      { c: config, after: AFTER_REST },
    );
    const start = Date.now();
    const onAt = await page.evaluate(() => performance.now());
    await page.getByTestId('worn-switch').click();
    await expect
      .poll(() => page.evaluate(() => (window as unknown as Hook).__fall.done), { timeout: 150_000, intervals: [500] })
      .toBe(true);
    const wallS = (Date.now() - start) / 1000;
    const rec = await page.evaluate(() => (window as unknown as Hook).__fall);

    const steps = rec.s.map((s) => s[0] ?? 0);
    const restAt = rec.s.find((s) => (s[1] ?? -1) >= 0)?.[1] ?? NaN;
    const first = steps.findIndex((n) => n > 0);
    const last = steps.findIndex((n) => n >= restAt);
    expect(first, 'it steps').toBeGreaterThan(0);
    expect(last, 'it comes to rest').toBeGreaterThan(first);
    // Intervals ending on a frame that stepped: the frame before the first step closes the
    // first one.
    const intervals: number[] = [];
    for (let i = first; i <= last; i++) intervals.push((rec.t[i] ?? NaN) - (rec.t[i - 1] ?? NaN));
    // Every distinct GPU reading that holds the solver.
    const solve: number[] = [];
    const gpuFrame: number[] = [];
    let seen = -1;
    for (const [, , serial, ms, passes, all] of rec.s) {
      if (serial === undefined || serial < 0 || serial === seen) continue;
      seen = serial;
      if ((passes ?? 0) > 0) {
        solve.push(ms ?? NaN);
        gpuFrame.push(all ?? NaN);
      }
    }
    // Frames of the fall that did not step: none at 60 Hz; at 120 Hz every other one, since
    // the fall follows the time (D94a).
    let still = 0;
    for (let i = first + 1; i <= last; i++) if (steps[i] === steps[i - 1]) still += 1;
    const report = {
      config,
      size: avatar?.size,
      easeMm: avatar?.easeMm,
      adapter: gpu,
      frameMs: stats(intervals),
      over17_5: intervals.filter((x) => x > 17.5).length,
      solveMs: solve.length ? stats(solve) : null,
      gpuFrameMs: gpuFrame.length ? stats(gpuFrame) : null,
      restAtSteps: restAt,
      simulatedS: Math.round((restAt / 60) * 1000) / 1000,
      fallFrames: last - first + 1,
      framesWithoutStep: still,
      fallRealS: Math.round(((rec.t[last] ?? NaN) - (rec.t[first - 1] ?? NaN))) / 1000,
      wallS,
      // From just before the click on "Addosso" to the frame that finds the dress at rest, on
      // the clock of the animation frames: what the user waits (`real/drape_rest_abito_44`).
      onToRestS: Math.round((rec.t[last] ?? NaN) - onAt) / 1000,
    };
    console.log(`fall-measure ${JSON.stringify(report)}`);
    // The criteria of M4 (3 and 4) on the product configuration: from "Addosso" to rest within 5 s
    // of real time, and at least 95% of the frames of the fall within 17.5 ms.
    if (config.name.startsWith('product')) {
      expect(report.onToRestS, 'seconds from "Addosso" to rest').toBeLessThanOrEqual(5);
      expect(report.over17_5 / intervals.length, `frames over 17.5 ms: ${report.over17_5} of ${intervals.length}`).toBeLessThanOrEqual(0.05);
    }
  });
}
