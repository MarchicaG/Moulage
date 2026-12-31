import { CENTRE_BACK, CENTRE_FRONT, type CurveView, type SeamView } from '../generated';
import { layPieces, type SamplePiece, type sampleTable } from './fakeClient';

/** The lines of {@link sampleShirt} that a test names. */
export const SHIRT = { neckline: 0, hem: 1, side: 2, sleeveEnd: 6 } as const;

/**
 * A blouse for the table without the core (M10): half a front on the fold, half a back sewn at the centre, and a long
 * sleeve. Lines: 0 neckline, 1 hem, 2 side, 3 shoulder, 4 armhole, 5 seam of the sleeve, 6 its end. The front is on the
 * fold, so a collar has nowhere to open. Shapes and lengths are only plausible.
 */
export function sampleShirt(): ReturnType<typeof sampleTable> {
  const free = (curve: number, points: [number, number][], allowanceMm = 10) => ({ curve, kind: 'free' as const, allowanceMm, points });
  const seam = (curve: number, points: [number, number][]) => ({ curve, kind: 'seam' as const, allowanceMm: 10, points });
  const at = (dx: number, points: [number, number][]) => points.map(([x, y]): [number, number] => [x + dx, y]);
  const ok = { type: 'ok' } as const;
  const samples: SamplePiece[] = [
    {
      view: { id: 0, name: 'Davanti', copies: 'one', cut: 'fold', color: 0x4e79a7, status: ok, areaMm2: 130_000 },
      atMm: [30, 30],
      tightPct: 1.2,
      loosePct: 0.6,
      // The other half is on its left.
      edges: [
        { curve: CENTRE_FRONT, kind: 'fold', allowanceMm: 0, centre: CENTRE_FRONT, points: at(250, [[0, 85], [0, 600]]) },
        free(1, at(250, [[0, 600], [120, 602], [240, 600]]), 20),
        seam(2, at(250, [[240, 600], [225, 410], [235, 230]])),
        seam(4, at(250, [[235, 230], [205, 190], [190, 120], [185, 50]])),
        seam(3, at(250, [[185, 50], [70, 10]])),
        free(0, at(250, [[70, 10], [62, 50], [40, 75], [0, 85]])),
      ],
      grain: [[370, 520], [370, 160]],
    },
    {
      view: { id: 1, name: 'Dietro', copies: 'mirroredPair', cut: 'pair', color: 0xf28e2b, status: ok, areaMm2: 135_000 },
      atMm: [560, 30],
      tightPct: 1.4,
      loosePct: 0.8,
      edges: [
        seam(2, [[5, 230], [15, 410], [0, 600]]),
        free(1, [[0, 600], [120, 602], [240, 600]], 20),
        { curve: CENTRE_BACK, kind: 'centreSeam', allowanceMm: 10, centre: CENTRE_BACK, points: [[240, 600], [240, 25]] },
        free(0, [[240, 25], [205, 23], [180, 14], [170, 5]]),
        seam(3, [[170, 5], [55, 45]]),
        seam(4, [[55, 45], [48, 120], [35, 190], [5, 230]]),
      ],
      grain: [[130, 520], [130, 160]],
    },
    {
      view: { id: 2, name: 'Manica', copies: 'mirroredPair', cut: 'pair', color: 0x59a14f, status: ok, areaMm2: 150_000 },
      atMm: [850, 30],
      tightPct: 0.9,
      loosePct: 0.5,
      edges: [
        seam(5, [[0, 150], [45, 590]]),
        free(6, [[45, 590], [180, 594], [315, 590]], 20),
        seam(5, [[315, 590], [360, 150]]),
        seam(4, [[360, 150], [300, 55], [180, 0], [60, 55], [0, 150]]),
      ],
      grain: [[180, 500], [180, 140]],
    },
  ];
  const { pieces, geometry } = layPieces(samples, [1, 6]);
  const len = (piece: number, edge: number): number => pieces[piece]?.edges[edge]?.lenMm ?? 0;
  const join = (label: number, a: [number, number], b: [number, number]): SeamView => ({
    label,
    kind: 'join',
    sides: [{ piece: a[0], edge: a[1] }, { piece: b[0], edge: b[1] }],
    diffMm: null,
    sewnMm: [len(...a), len(...b)],
  });
  const curve = (id: number, lengthMm: number): CurveView => ({ id, kind: 'spline', nodeCount: 4, closed: false, lengthMm, stale: false, problem: null, dropMm: 0, fanDeg: null, innerCutMm: null });
  return {
    pieces: samples.map((s) => s.view),
    lines: { curves: [curve(0, 194), curve(1, 480), curve(2, 370), curve(3, 122), curve(4, 460), curve(5, 442), curve(6, 270)], symmetry: true },
    pattern: {
      tableMm: [1240, 670],
      pieces,
      seams: [join(0, [0, 4], [1, 4]), join(1, [0, 2], [1, 0]), join(2, [0, 3], [2, 3]), join(3, [2, 0], [2, 2]), join(4, [1, 2], [1, 2])],
      pages: null,
      closedAround: false,
      fabric: { type: 'need', lengthMm: 1600, foldedMm: 1600, widthMm: 1400 },
      sewing: [
        { kind: 'seam', label: 0, count: 2 },
        { kind: 'seam', label: 2, count: 2 },
        { kind: 'hem', label: 0, count: 0 },
      ],
      // The borders are told, so the core says which lines can have what.
      entry: { verdict: 'yes', silence: null, way: null, side: null, at: null, needMm: 0, haveMm: 0, shoulders: false, ring: [], sectionY: null, opened: true, oneShoulder: false, remedy: null, also: null, widen: [], widenZips: 0 },
      faceable: [0],
    },
    geometry,
  };
}
