// Benchmarks: absolute budgets (benches/budgets.json) and 10% regression against a per-machine
// baseline. See docs/plans/M0.md, section 7.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { root } from '../lib/env.mjs';
import { run, logged, tail } from '../lib/run.mjs';

const THRESHOLD = 1.1;
const criterionDir = path.join(root, 'target', 'criterion');
const gpuFile = path.join(root, 'target', 'mou-bench', 'gpu.json');
const gpuClothFile = path.join(root, 'target', 'mou-bench', 'gpu_cloth.json');
const gpuNormalsFile = path.join(root, 'target', 'mou-bench', 'gpu_sim_normals.json');
const gpuSimFile = path.join(root, 'target', 'mou-bench', 'gpu_sim.json');
const gpuFallFile = path.join(root, 'target', 'mou-bench', 'gpu_fall.json');
const gpuFlounceFallFile = path.join(root, 'target', 'mou-bench', 'gpu_fall_flounce.json');
const gpuShellFile = path.join(root, 'target', 'mou-bench', 'gpu_shell.json');

// Criterion group -> cargo package and bench target, to re-run one benchmark. The benches of
// mou-mesh and mou-geodesic live in their crates (D28); the core and cross-crate ones in benches/.
const BENCH_TARGETS = {
  core: ['mou-benches', 'core_bus'],
  scene: ['mou-benches', 'scene'],
  real: ['mou-benches', 'body_real'],
  mesh: ['mou-mesh', 'mesh'],
  body: ['mou-mesh', 'body'],
  geodesic: ['mou-geodesic', 'geodesic'],
  cut: ['mou-mesh', 'body'],
  pattern: ['mou-pattern', 'pattern'],
  io: ['mou-benches', 'pdf_real'],
  // No target: a benchmark of the simulation not listed below is looked for in every target.
  sim: ['mou-benches', null],
};

// Benchmarks that live outside the target of their group: the flattening of the reference
// bodice and the openings of the reference skirt (M3-T21, D59) need mou-core, which mou-pattern
// cannot reach (M2-T18). The benchmarks of the simulation each have a target of their own in
// benches/ (M4: several agents write them at once).
const ID_TARGETS = {
  'pattern/flatten_bodice_front': ['mou-benches', 'pattern_real'],
  'pattern/spread': ['mou-benches', 'pattern_real'],
  'pattern/spread_to_fan': ['mou-benches', 'pattern_real'],
  'sim/mesh_piece_5k': ['mou-benches', 'sim'],
  'sim/sew_abito': ['mou-benches', 'sim_sew'],
  'sim/loops_abito': ['mou-benches', 'sim_sew'],
  'sim/pack_25k': ['mou-benches', 'sim_pack'],
  'sim/pack_touch_25k': ['mou-benches', 'sim_pack'],
  'sim/place_abito': ['mou-benches', 'sim_place'],
  'sim/sdf_body': ['mou-benches', 'sim_sdf'],
  'scene/drape_build_abito': ['mou-benches', 'drape'],
  'scene/drape_build_abito_volant': ['mou-benches', 'drape'],
  'scene/drape_idle': ['mou-benches', 'drape'],
  'scene/zip_drag': ['mou-benches', 'closing'],
  'scene/band_drag': ['mou-benches', 'closing'],
  'scene/facings_abito': ['mou-benches', 'closing'],
  'scene/pockets': ['mou-benches', 'closing'],
  'scene/laps_abito': ['mou-benches', 'closing'],
  // A sketch point placed on the body (M6-T03): needs the taut line of mou-geodesic.
  'body/place_point': ['mou-geodesic', 'place'],
};

// Budgets whose numbers come from the headless runner, not from criterion (step 3e).
const HEADLESS_IDS = new Set(['real/drape_rest_abito_44', 'real/drape_rest_gonna_elastico_44']);

const readJson = (f) => JSON.parse(fs.readFileSync(f, 'utf8'));

function machineKey() {
  const cpu = (os.cpus()[0]?.model ?? 'unknown-cpu').toLowerCase();
  const plat = { darwin: 'macos', win32: 'windows' }[process.platform] ?? process.platform;
  const clean = (s) => s.replace(/\((r|tm)\)/g, '').replace(/@.*$/, '').replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
  return `${clean(cpu)}-${plat}-${os.arch()}`;
}

/** Reads criterion results: { 'group/name': { median, lower, upper } } in ns. */
function readCriterion() {
  const out = {};
  if (!fs.existsSync(criterionDir)) return out;
  for (const group of fs.readdirSync(criterionDir)) {
    const gdir = path.join(criterionDir, group);
    if (group === 'report' || !fs.statSync(gdir).isDirectory()) continue;
    for (const name of fs.readdirSync(gdir)) {
      const f = path.join(gdir, name, 'new', 'estimates.json');
      if (!fs.existsSync(f)) continue;
      const m = readJson(f).median;
      out[`${group}/${name}`] = {
        median: m.point_estimate,
        lower: m.confidence_interval.lower_bound,
        upper: m.confidence_interval.upper_bound,
      };
    }
  }
  return out;
}

const fmtNs = (ns) => (ns >= 1000 ? `${(ns / 1000).toFixed(2)} us` : `${ns.toFixed(1)} ns`);

export default function bench(ctx) {
  const budgets = readJson(path.join(root, 'benches', 'budgets.json'));

  // 1. Criterion. Start clean so benchmarks removed from the code do not linger.
  fs.rmSync(criterionDir, { recursive: true, force: true });
  if (!ctx.sh('cargo', ['bench', '--workspace', '--benches']).ok) return ctx.result();
  let results = readCriterion();
  if (Object.keys(results).length === 0) {
    ctx.fail('no criterion results found under target/criterion');
    return ctx.result();
  }

  // 2. GPU timings.
  fs.rmSync(gpuFile, { force: true });
  let gpu = null;
  const head = logged('bench', run('cargo', ['run', '-p', 'mou-core', '--release', '--example', 'headless', '--', '--frames', '120', '--out', gpuFile]));
  if (head.ok && fs.existsSync(gpuFile)) {
    gpu = readJson(gpuFile);
  } else if (ctx.opts.strict) {
    ctx.fail(`headless example failed (GPU timings required under --strict)\n${tail(head.out)}`);
  } else {
    ctx.warn('GPU timings unavailable: headless example failed (no adapter?)');
  }

  const notes = [];

  // 3. Absolute budgets.
  const over = (label, value, budget, fmt) => {
    notes.push(`${label} ${fmt(value)}/${fmt(budget.max)}`);
    if (value > budget.max) ctx.fail(`${label}: ${fmt(value)} exceeds budget ${fmt(budget.max)}`);
  };
  const ns = (v) => fmtNs(v);
  const ms = (v) => `${v.toFixed(3)} ms`;
  const toNs = (b) => ({ max: b.unit === 'ms' ? b.max * 1e6 : b.unit === 'us' ? b.max * 1e3 : b.max });
  for (const [id, r] of Object.entries(results)) {
    const b = budgets[id];
    if (!b) ctx.fail(`benchmark ${id} has no entry in benches/budgets.json`);
    else over(id, r.median, toNs(b), ns);
  }
  for (const id of Object.keys(budgets)) {
    if (!/^(core|mesh|body|geodesic|real|scene|cut|pattern|io|sim)\//.test(id) || results[id] || HEADLESS_IDS.has(id)) continue;
    // A budget with "from" (the M2 stage that writes its benchmark) is not an error before then.
    if (budgets[id].from) {
      ctx.warn(`budgets.json lists ${id} (stage ${budgets[id].from}): benchmark not written yet`);
      continue;
    }
    const msg = `budgets.json lists ${id} but no such benchmark ran`;
    // core/* exist since M0; the others appear as the tasks land (real/* only with the body asset).
    if (id.startsWith('core/') || ctx.opts.strict) ctx.fail(msg);
    else ctx.warn(msg);
  }
  if (gpu) {
    if (gpu.timestampQuery === false) {
      ctx.warn('GPU timestamp queries unsupported on this adapter: GPU budgets not checked');
    } else if ((gpu.gpuSamples ?? 0) < (gpu.frames ?? 0) / 2) {
      // Readings are dropped when a timestamp pair is invalid: with too few left the medians
      // below would be 0 and every budget would pass.
      ctx.fail(`GPU timings unreliable: ${gpu.gpuSamples ?? 0} valid samples out of ${gpu.frames ?? 0} frames`);
    } else {
      // Since M4-T09 the headless frame wears the dress of the golden `abito` (body, lines,
      // pieces, garment and its normals pass): `gpu/main` and `gpu/total` include the garment.
      if (!gpu.clothTriangles) ctx.warn('headless: no garment on the body, gpu/main measured without it');
      over('gpu/main', gpu.passes?.main ?? 0, budgets['gpu/main'], ms);
      over('gpu/total', gpu.passesTotalMs ?? 0, budgets['gpu/total'], ms);
      if (gpu.passes?.['sim.normals'] != null) {
        over(`gpu/sim_normals(abito ${Math.round(gpu.clothTriangles / 1000)}k)`, gpu.passes['sim.normals'], budgets['gpu/sim_normals'], ms);
      }
    }
  }

  // 3a. The `main` pass with the shell of the ease (D97, M4-c m6): the body of a new project
  // with 20 mm of ease and no garment, so a second, translucent body is drawn. Same budget.
  fs.rmSync(gpuShellFile, { force: true });
  const shell = logged('bench', run('cargo', ['run', '-p', 'mou-core', '--release', '--example', 'headless', '--', '--bare', '--ease', '20', '--frames', '120', '--out', gpuShellFile]));
  if (shell.ok && fs.existsSync(gpuShellFile)) {
    const sh = readJson(gpuShellFile);
    if (!sh.shell) {
      ctx.fail('headless --ease 20: the shell of the ease is not drawn, gpu/main measured without it');
    } else if (sh.timestampQuery === false) {
      ctx.warn('GPU timestamp queries unsupported: gpu/main with the shell not checked');
    } else if ((sh.gpuSamples ?? 0) < (sh.frames ?? 0) / 2) {
      ctx.fail(`GPU timings with the shell unreliable: ${sh.gpuSamples ?? 0} valid samples out of ${sh.frames ?? 0} frames`);
    } else {
      over('gpu/main+shell(ease 20)', sh.passes?.main ?? 0, budgets['gpu/main'], ms);
    }
  } else if (ctx.opts.strict) {
    ctx.fail(`headless --ease 20 failed (GPU timings required under --strict)\n${tail(shell.out)}`);
  } else {
    ctx.warn('GPU timings with the shell unavailable: headless --ease 20 failed (no adapter?)');
  }

  // 3b. The `main` pass with a 100k-triangle garment over the body (M4-T08), same budget.
  fs.rmSync(gpuClothFile, { force: true });
  const cloth = logged('bench', run('cargo', ['run', '-p', 'mou-render', '--release', '--example', 'main_cloth', '--', '--frames', '120', '--out', gpuClothFile]));
  if (cloth.ok && fs.existsSync(gpuClothFile)) {
    const c = readJson(gpuClothFile);
    if (c.timestampQuery === false) {
      ctx.warn('GPU timestamp queries unsupported: gpu/main with the cloth not checked');
    } else if ((c.gpuSamples ?? 0) < (c.frames ?? 0) / 2) {
      ctx.fail(`GPU timings with the cloth unreliable: ${c.gpuSamples ?? 0} valid samples out of ${c.frames ?? 0} frames`);
    } else {
      over(`gpu/main+cloth${Math.round((c.clothTriangles ?? 0) / 1000)}k`, c.passes?.main ?? 0, budgets['gpu/main'], ms);
    }
  } else if (ctx.opts.strict) {
    ctx.fail(`main_cloth example failed (GPU timings required under --strict)\n${tail(cloth.out)}`);
  } else {
    ctx.warn('GPU timings with the cloth unavailable: main_cloth example failed (no adapter?)');
  }

  // 3c. The normals pass of the simulation on 50 thousand vertices (M4-T10).
  fs.rmSync(gpuNormalsFile, { force: true });
  const normals = logged('bench', run('cargo', ['run', '-p', 'mou-sim', '--features', 'gpu', '--release', '--example', 'sim_normals', '--', '--frames', '120', '--out', gpuNormalsFile]));
  if (normals.ok && fs.existsSync(gpuNormalsFile)) {
    const n = readJson(gpuNormalsFile);
    if (n.timestampQuery === false) {
      ctx.warn('GPU timestamp queries unsupported: gpu/sim_normals not checked');
    } else if ((n.gpuSamples ?? 0) < (n.frames ?? 0) / 2) {
      ctx.fail(`GPU timings of the normals unreliable: ${n.gpuSamples ?? 0} valid samples out of ${n.frames ?? 0} frames`);
    } else {
      over('gpu/sim_normals', n.passes?.['sim.normals'] ?? 0, budgets['gpu/sim_normals'], ms);
    }
  } else if (ctx.opts.strict) {
    ctx.fail(`sim_normals example failed (GPU timings required under --strict)\n${tail(normals.out)}`);
  } else {
    ctx.warn('GPU timings of the normals unavailable: sim_normals example failed (no adapter?)');
  }

  // 3d. One step of the solver on 50 thousand vertices at 15 substeps (M4-T13). A frame whose
  // timestamps do not come back is dropped by the example, never counted as 0 ms.
  fs.rmSync(gpuSimFile, { force: true });
  const sim = logged('bench', run('cargo', ['run', '-p', 'mou-sim', '--features', 'gpu', '--release', '--example', 'sim_solve', '--', '--frames', '120', '--substeps', '15', '--out', gpuSimFile]));
  if (sim.ok && fs.existsSync(gpuSimFile)) {
    const s = readJson(gpuSimFile);
    if (s.timestampQuery === false) {
      ctx.warn('GPU timestamp queries unsupported: gpu/sim not checked');
    } else if ((s.gpuSamples ?? 0) < (s.frames ?? 0) / 2 || s.passes?.['sim.solve'] == null) {
      ctx.fail(`GPU timings of the solver unreliable: ${s.gpuSamples ?? 0} valid samples out of ${s.frames ?? 0} frames`);
    } else {
      over(`gpu/sim(${Math.round((s.vertices ?? 0) / 1000)}k, ${s.substeps} substeps)`, s.passes['sim.solve'], budgets['gpu/sim'], ms);
    }
  } else if (ctx.opts.strict) {
    ctx.fail(`sim_solve example failed (GPU timings required under --strict)\n${tail(sim.out)}`);
  } else {
    ctx.warn('GPU timings of the solver unavailable: sim_solve example failed (no adapter?)');
  }

  // 3e. The dress of the golden `abito` at size 44 falling in the frame of the app, with the
  // passes of the product (D86: 30 substeps, the seams once), from the pose to the rest
  // (M4-T16b). The budget is on the 95th percentile of `sim.solve` over the frames that
  // stepped; the slowest is the first (cold caches and clocks) and is only reported.
  // The same run gives `real/drape_rest_abito_44` (M4-T28): from "Addosso" on to the frame
  // that finds the dress at rest, at the speed of the product (D100), on the 60 Hz clock of
  // the runner, the build in slices included.
  fs.rmSync(gpuFallFile, { force: true });
  const fall = logged('bench', run('cargo', ['run', '-p', 'mou-core', '--release', '--example', 'headless', '--', '--until-still', '--out', gpuFallFile]));
  if (fall.ok && fs.existsSync(gpuFallFile)) {
    const f = readJson(gpuFallFile);
    const solve = f.fall?.solveMs;
    if (f.timestampQuery === false) {
      ctx.warn('GPU timestamp queries unsupported: gpu/sim_abito_fall not checked');
    } else if (!solve || (solve.samples ?? 0) < (f.fall?.fallFrames ?? 0) / 2) {
      ctx.fail(`GPU timings of the fall unreliable: ${solve?.samples ?? 0} readings of the solver in ${f.fall?.fallFrames ?? 0} frames`);
    } else {
      over(`gpu/sim_abito_fall(p95, ${f.fall.substeps}x${f.fall.linkPasses})`, solve.p95, budgets['gpu/sim_abito_fall'], ms);
      notes.push(`gpu/sim_abito_fall median ${ms(solve.median)}, max ${ms(solve.max)}, rest after ${f.fall.simulatedS} s simulated`);
    }
    // `simulatedRestMs` is simulated time on a fake 60 Hz clock (frames x 16.67 ms), not wall time:
    // it is the time the user waits only while every frame fits in 16.7 ms (the web measure,
    // `npm run measure:fall`, checks that part in Chrome).
    if (typeof f.fall?.simulatedRestMs === 'number') {
      over(`real/drape_rest_abito_44(simulated time, speed ${f.fall.speed})`, f.fall.simulatedRestMs, budgets['real/drape_rest_abito_44'], ms);
    } else {
      ctx.fail('headless --until-still gave no simulatedRestMs: real/drape_rest_abito_44 not checked');
    }
    // `gpu/frame`: the whole GPU frame (all passes) of the frames that stepped, 95th percentile.
    const frame = f.fall?.gpuFrameMs;
    if (f.timestampQuery === false) {
      // already warned above
    } else if (typeof frame?.p95 === 'number') {
      over('gpu/frame(abito fall, p95)', frame.p95, budgets['gpu/frame'], ms);
    } else {
      ctx.fail('headless --until-still gave no gpuFrameMs.p95: gpu/frame not checked');
    }
  } else if (ctx.opts.strict) {
    ctx.fail(`headless --until-still failed (GPU timings required under --strict)\n${tail(fall.out)}`);
  } else {
    ctx.warn('GPU timings of the fall unavailable: headless --until-still failed (no adapter?)');
  }

  // 3e bis. The dress with a flounce in its side seams and the wheel skirt with one on its hem (M8), the
  // garment that a flounce makes the most folds of: the 95th percentile of `sim.solve`, as above. Then
  // the skirt pulled on by an elastic (M11), also from "Addosso" to its rest.
  for (const [name, flags, rest] of [
    ['gpu/sim_abito_volant_fall', ['--flounce']],
    ['gpu/sim_gonna_ruota_volant_fall', ['--flounce', '--skirt']],
    ['gpu/sim_gonna_elastico_fall', ['--elastic'], 'real/drape_rest_gonna_elastico_44'],
  ]) {
    fs.rmSync(gpuFlounceFallFile, { force: true });
    const flounced = logged('bench', run('cargo', ['run', '-p', 'mou-core', '--release', '--example', 'headless', '--', '--until-still', ...flags, '--out', gpuFlounceFallFile]));
    if (flounced.ok && fs.existsSync(gpuFlounceFallFile)) {
      const f = readJson(gpuFlounceFallFile);
      const solve = f.fall?.solveMs;
      if (f.timestampQuery === false) {
        ctx.warn(`GPU timestamp queries unsupported: ${name} not checked`);
      } else if (!solve || (solve.samples ?? 0) < (f.fall?.fallFrames ?? 0) / 2) {
        ctx.fail(`GPU timings of the fall unreliable (${name}): ${solve?.samples ?? 0} readings of the solver in ${f.fall?.fallFrames ?? 0} frames`);
      } else {
        over(`${name}(p95, ${f.fall.substeps}x${f.fall.linkPasses})`, solve.p95, budgets[name], ms);
        notes.push(`${name} median ${ms(solve.median)}, max ${ms(solve.max)}, rest after ${f.fall.simulatedS} s simulated`);
      }
      if (rest && typeof f.fall?.simulatedRestMs === 'number') {
        over(`${rest}(simulated time, speed ${f.fall.speed})`, f.fall.simulatedRestMs, budgets[rest], ms);
      } else if (rest) {
        ctx.fail(`headless --until-still gave no simulatedRestMs: ${rest} not checked`);
      }
    } else if (ctx.opts.strict) {
      ctx.fail(`headless --until-still ${flags.join(' ')} failed (GPU timings required under --strict)\n${tail(flounced.out)}`);
    } else {
      ctx.warn(`GPU timings of the fall unavailable (${name}): headless failed (no adapter?)`);
    }
  }

  // 3f. The same fall in Chrome, in real time (M4 criteria 3 and 4, M3 of the M4 review): the dress
  // at rest within 5 s of the click and 95% of the frames within 17.5 ms, asserted by
  // `apps/web/e2e/fallMeasure.spec.ts` on the product configuration. Skipped with a warning when
  // there is no Chrome with a GPU (and in --ci, which has none).
  if (!ctx.opts.ci && !ctx.opts.updateBaseline && fs.existsSync(path.join(root, 'apps', 'web', 'node_modules'))) {
    const web = logged('bench', run('npm', ['run', 'measure:fall', '--', '-g', 'product'], { cwd: path.join(root, 'apps', 'web'), timeout: 300_000 }));
    if (web.ok) {
      const line = /fall-measure (\{.*\})/.exec(web.out)?.[1];
      if (line) {
        const m = JSON.parse(line);
        notes.push(`chrome fall: rest ${m.onToRestS} s/5, ${m.over17_5} of ${m.frameMs.n} frames over 17.5 ms`);
      }
    } else if (/no ?WebGpu|noAdapter|unsupported|Executable doesn't exist|chrome.*not found/i.test(web.out)) {
      ctx.warn('Chrome fall measure skipped: no Chrome with WebGPU here');
    } else {
      ctx.fail(`Chrome fall measure (npm run measure:fall): ${web.shown} (exit ${web.code})\n${tail(web.out)}`);
    }
  }

  // 4. Regression against the baseline of this machine.
  const key = machineKey();
  const baseFile = path.join(root, 'benches', 'baselines', `${key}.json`);
  if (ctx.opts.updateBaseline) {
    if (ctx.failed) return ctx.result();
    fs.mkdirSync(path.dirname(baseFile), { recursive: true });
    fs.writeFileSync(baseFile, `${JSON.stringify({ key, date: new Date().toISOString().slice(0, 10), unit: 'ns', benchmarks: results }, null, 2)}\n`);
    ctx.note(`baseline written: benches/baselines/${key}.json`);
    return ctx.result();
  }
  if (!ctx.opts.ci) {
    if (!fs.existsSync(baseFile)) {
      const msg = `no baseline for this machine (${key}): absolute budgets only`;
      if (ctx.opts.strict) ctx.fail(msg);
      else ctx.warn(msg);
    } else {
      const base = readJson(baseFile).benchmarks ?? {};
      for (const [id, r] of Object.entries(results)) {
        const b = base[id];
        if (!b) {
          ctx.warn(`${id}: not in baseline (run --update-baseline)`);
          continue;
        }
        if (r.lower > b.median * THRESHOLD) {
          // One re-run before failing: laptop noise must not eat the retry budget.
          const [group] = id.split('/');
          const [pkg, target] = ID_TARGETS[id] ?? BENCH_TARGETS[group] ?? ['mou-benches', null];
          const sel = target ? ['--bench', target] : [];
          ctx.sh('cargo', ['bench', '-p', pkg, ...sel, '--', id, '--exact'], { label: `rerun ${id}` });
          const again = readCriterion()[id];
          if (again) {
            results = { ...results, [id]: again };
            r.lower = again.lower;
            r.median = again.median;
          }
          if (r.lower > b.median * THRESHOLD) {
            ctx.fail(`${id}: regression, lower bound ${fmtNs(r.lower)} > baseline ${fmtNs(b.median)} x ${THRESHOLD}`);
          } else {
            ctx.warn(`${id}: first run looked slower, re-run ok (${fmtNs(r.median)} vs ${fmtNs(b.median)})`);
          }
        } else if (r.upper < b.median / THRESHOLD) {
          ctx.warn(`${id}: ${fmtNs(r.median)} is >10% faster than baseline ${fmtNs(b.median)}: update the baseline`);
        }
      }
    }
  }
  ctx.note(notes.join(', '));
  return ctx.result();
}
