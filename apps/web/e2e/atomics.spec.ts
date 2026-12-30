import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';

/**
 * The probe of the atomics in the browser (AC-T05, first commit; plan
 * docs/plans/autocollisione.md §8, AC-D7): `crates/mou-sim/src/shaders/cells.wgsl`, as the
 * crate compiles it, is compiled by Chrome's WebGPU (Tint) and run with the layout and the
 * four dispatches of `mou_sim::gpu::cells` on random items. The counts and offsets are those
 * of a reference here, word for word, on tables from one bucket to 65 536, and the same on
 * ten runs. Plain WebGPU from the page: the probe is not wired into the solver yet.
 */

const SOURCE = readFileSync(new URL('../../../crates/mou-sim/src/shaders/cells.wgsl', import.meta.url), 'utf8');
const BLOCK = 256;

/** The bucket of `cells.wgsl`: x plus the hash of Teschner et al. 2003 of y and z, masked; u32 wraps. */
function bucketOf(x: number, y: number, z: number, mask: number): number {
  return ((x + (Math.imul(y, 19349663) ^ Math.imul(z, 83492791))) & mask) >>> 0;
}

/** As `items` of tests/gpu_cells.rs in spirit: most in a small cube, one in 17 far away. */
function items(n: number, seed: number): Int32Array {
  let s = seed >>> 0 || 1;
  const next = () => {
    s ^= s << 13;
    s ^= s >>> 17;
    s ^= s << 5;
    return s >>> 0;
  };
  const out = new Int32Array(4 * n);
  for (let k = 0; k < n; k++) {
    for (let c = 0; c < 3; c++) {
      out[4 * k + c] = k % 17 === 0 ? (next() % 2_000_000_000) * (c === 1 ? -1 : 1) : (next() % 41) - 20;
    }
  }
  return out;
}

function reference(cells: Int32Array, table: number): number[] {
  const out = new Array<number>(table + 1).fill(0);
  for (let k = 0; k < cells.length / 4; k++) out[bucketOf(cells[4 * k]!, cells[4 * k + 1]!, cells[4 * k + 2]!, table - 1)]!++;
  let sum = 0;
  for (let b = 0; b <= table; b++) {
    const count = out[b]!;
    out[b] = sum;
    sum += count;
  }
  return out;
}

test('cells.wgsl: atomicAdd counts and the three-dispatch prefix sum equal the reference, same on ten runs', async ({ page }) => {
  test.setTimeout(120_000);
  const tables = [1, 2, 64, 256, 4096, 65_536];
  const inputs = tables.map((_, k) => Array.from(items(5000, k + 1)));
  await page.goto('/');
  const got = await page.evaluate(
    async ({ source, tables, inputs, block }) => {
      const gpu = (navigator as unknown as { gpu?: any }).gpu;
      if (!gpu) return { error: 'navigator.gpu missing' };
      const adapter = await gpu.requestAdapter();
      if (!adapter) return { error: 'no WebGPU adapter' };
      const device = await adapter.requestDevice();
      const errors: string[] = [];
      device.addEventListener('uncapturederror', (e: any) => errors.push(String(e.error?.message)));
      const module = device.createShaderModule({ code: source });
      const info = await module.getCompilationInfo();
      const messages = info.messages.filter((m: any) => m.type === 'error').map((m: any) => m.message);
      if (messages.length) return { error: `compile: ${messages.join('; ')}` };
      const S = (globalThis as any).GPUShaderStage.COMPUTE;
      const B = (globalThis as any).GPUBufferUsage;
      const layout = device.createBindGroupLayout({
        entries: [
          { binding: 0, visibility: S, buffer: { type: 'uniform' } },
          { binding: 1, visibility: S, buffer: { type: 'read-only-storage' } },
          { binding: 2, visibility: S, buffer: { type: 'storage' } },
          { binding: 3, visibility: S, buffer: { type: 'storage' } },
        ],
      });
      const pipelineLayout = device.createPipelineLayout({ bindGroupLayouts: [layout] });
      const pipeline = (entryPoint: string) =>
        device.createComputePipeline({ layout: pipelineLayout, compute: { module, entryPoint } });
      const [count, scanBlocks, scanTotals, addOffsets] = ['cells_count', 'cells_scan_blocks', 'cells_scan_totals', 'cells_add_offsets'].map(pipeline);
      const adapterInfo = adapter.info ? `${adapter.info.vendor} ${adapter.info.architecture}` : '';
      const results: number[][][] = [];
      for (let t = 0; t < tables.length; t++) {
        const table = tables[t]!;
        const data = new Int32Array(inputs[t]!);
        const n = data.length / 4;
        const blocks = Math.ceil(table / block);
        const make = (bytes: number, usage: number) => device.createBuffer({ size: Math.max(bytes, 16), usage });
        const params = make(16, B.UNIFORM | B.COPY_DST);
        device.queue.writeBuffer(params, 0, new Uint32Array([n, table - 1, blocks, 0]));
        const itemBuf = make(data.byteLength, B.STORAGE | B.COPY_DST);
        device.queue.writeBuffer(itemBuf, 0, data);
        const cellsBytes = 4 * (table + 1);
        const cells = make(cellsBytes, B.STORAGE | B.COPY_DST | B.COPY_SRC);
        const sums = make(4 * blocks, B.STORAGE | B.COPY_DST);
        const bind = device.createBindGroup({
          layout,
          entries: [
            { binding: 0, resource: { buffer: params } },
            { binding: 1, resource: { buffer: itemBuf } },
            { binding: 2, resource: { buffer: cells, size: cellsBytes } },
            { binding: 3, resource: { buffer: sums, size: 4 * blocks } },
          ],
        });
        const staging = make(cellsBytes, B.MAP_READ | B.COPY_DST);
        const runs: number[][] = [];
        for (let r = 0; r < 10; r++) {
          device.queue.writeBuffer(cells, 0, new Uint32Array(table + 1).fill(0xdeadbeef));
          device.queue.writeBuffer(sums, 0, new Uint32Array(blocks).fill(0xdeadbeef));
          const encoder = device.createCommandEncoder();
          encoder.clearBuffer(cells, 0, cellsBytes);
          const pass = encoder.beginComputePass();
          pass.setBindGroup(0, bind);
          pass.setPipeline(count);
          pass.dispatchWorkgroups(Math.ceil(n / block));
          pass.setPipeline(scanBlocks);
          pass.dispatchWorkgroups(blocks);
          pass.setPipeline(scanTotals);
          pass.dispatchWorkgroups(1);
          pass.setPipeline(addOffsets);
          pass.dispatchWorkgroups(blocks);
          pass.end();
          encoder.copyBufferToBuffer(cells, 0, staging, 0, cellsBytes);
          device.queue.submit([encoder.finish()]);
          await staging.mapAsync(1 /* GPUMapMode.READ */);
          runs.push(Array.from(new Uint32Array(staging.getMappedRange().slice(0, cellsBytes))));
          staging.unmap();
        }
        results.push(runs);
      }
      await device.queue.onSubmittedWorkDone();
      return { results, errors, adapterInfo };
    },
    { source: SOURCE, tables, inputs, block: BLOCK },
  );
  if ('error' in got) throw new Error(`WebGPU probe could not run: ${got.error}`);
  console.log(`atomics probe on: ${got.adapterInfo}`);
  expect(got.errors).toEqual([]);
  tables.forEach((table, t) => {
    const expected = reference(new Int32Array(inputs[t]!), table);
    expect(expected[table]).toBe(5000);
    got.results[t]!.forEach((run, r) => expect(run, `table ${table}, run ${r}`).toEqual(expected));
  });
});
