import { describe, expect, it } from 'vitest';
import { hemGripAt, type PiecePath, type ScreenRect } from './patternLogic';

/** A piece at (100, 0) whose hem runs along its right side, as one turned on the sheets: outside it is to the right. */
const piece = { atMm: [100, 0], hem: 0, edges: [{ mid: [200, 150], inward: [-1, 0] }] } as unknown as PiecePath;

describe('the grip of a hem', () => {
  it('is just outside the hem line', () => {
    expect(hemGripAt(piece, 0.5)).toEqual([344, 150]);
    expect(hemGripAt({ ...piece, hem: null }, 0.5)).toBeNull();
  });

  it('goes just inside where it would cover the name of the piece beside it', () => {
    // The name of the next piece, px on screen: over the place outside.
    const name: ScreenRect = [160, 66, 230, 84];
    expect(hemGripAt(piece, 0.5, [name])).toEqual([256, 150]);
    // A name far from it changes nothing; one on each side leaves it where it was.
    expect(hemGripAt(piece, 0.5, [[400, 66, 470, 84]])).toEqual([344, 150]);
    expect(hemGripAt(piece, 0.5, [name, [110, 66, 140, 84]])).toEqual([344, 150]);
  });
});
