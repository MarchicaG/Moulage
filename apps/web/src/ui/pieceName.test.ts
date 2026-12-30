import { describe, expect, it } from 'vitest';
import type { PieceView } from '../generated';
import { nameToSend, pieceLabel, shownName, statusText } from './piecesLogic';

const piece = (id: number, name: string, label?: string | null): PieceView =>
  ({ id, name, copies: 'one', cut: 'one', color: 0, status: { type: 'ok' }, areaMm2: 0, ...(label === undefined ? {} : { label }) }) as PieceView;

describe('the name of a piece in the current language', () => {
  const ps = [piece(1, 'Davanti', 'Front'), piece(2, 'La mia manica'), piece(3, 'Dietro', null), piece(4, '')];

  it('is the label of the core where there is one, else the name as it was typed', () => {
    expect(ps.map(shownName)).toEqual(['Front', 'La mia manica', 'Dietro', '']);
    expect(ps.map((p) => pieceLabel(ps, p.id))).toEqual(['Front', 'La mia manica', 'Dietro', 'Pezzo 4']);
    expect(statusText({ type: 'twin', of: 1 }, ps)).toContain('Front');
  });

  it('typed over is sent as typed, and typed back is the stored name', () => {
    const start = { name: 'Davanti', shown: 'Front' };
    expect(nameToSend('Front panel', start)).toBe('Front panel');
    expect(nameToSend('Front', start)).toBe('Davanti');
    expect(nameToSend('', start)).toBe('');
  });
});
