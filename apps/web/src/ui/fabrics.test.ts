import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { strings } from '../strings';

/** The union as the core exports it (`generated/FabricPreset.ts`, from `FabricPreset` in Rust). */
function generatedFabrics(): string[] {
  const text = readFileSync(new URL('../generated/FabricPreset.ts', import.meta.url), 'utf8');
  const union = /export type FabricPreset = ([^;]+);/.exec(text)?.[1] ?? '';
  return [...union.matchAll(/"([^"]+)"/g)].map((m) => m[1]!);
}

describe('the fabric chips (M4-c m5)', () => {
  it('offer exactly the presets of the core, in its order', () => {
    const generated = generatedFabrics();
    expect(generated.length).toBeGreaterThan(0);
    expect(strings.worn.fabrics.map((f) => f.key)).toEqual(generated);
  });
});
