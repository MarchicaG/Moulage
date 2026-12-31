import type { CentreKind, LapProblem, Copies, EdgeEnd, FlattenIssueKind, GatherView, GuideView, Mode, PatternEdgeKind, PatternPieceView, PatternRefusal, PatternView, PieceView, SeamView, SelectionView, SpreadAsk } from '../generated';
import { CENTRE_BACK } from '../generated';
import { elasticOn } from './elasticLogic';
import { fmt } from '../i18n';
import { strings } from '../strings';
import { cssColor, pieceLabel } from './piecesLogic';

/** One stretch of a piece outline, ready for SVG. */
export interface EdgePath {
  /** Index in the `edges` of the piece (what a seam side points to). */
  index: number;
  curve: number;
  kind: PatternEdgeKind;
  d: string;
  lenMm: number;
  allowanceMm: number;
  dropMm: number;
  /** Middle of the stretch (by length), in the frame of the piece. */
  mid: readonly [number, number];
  /** Unit vector from the middle of the stretch towards the inside of the piece. */
  inward: readonly [number, number];
  /** The core says it is a hem: dragging it down lengthens the garment. */
  hem: boolean;
  /** How far the core opened the stretch (1: not opened or refused), the turn along its line and the gathering, as the core says them. */
  spread: number;
  turnDeg: number;
  gather: GatherView | null;
  /** What the document asks of the opening (it stays while the opening is refused), "Arriccia" as the document has it, and how far the whole garment turns along a hem. */
  asked: SpreadAsk | null;
  gathered: boolean;
  wheelDeg: number;
  /** The stretch can be opened: it is free or a seam (not a dart, a fold or a centre). */
  openable: boolean;
  /** Its two ends, in the frame of the piece, with the unit vector that leaves the stretch there (where its handle goes). */
  ends: { first: readonly [number, number]; firstOut: readonly [number, number]; last: readonly [number, number]; lastOut: readonly [number, number] };
  /** The points of a gathered stretch (x, y pairs), which `PatternPiece` draws as a wave at the zoom of the table; `null` otherwise. */
  wavePts: Float32Array | null;
}

/** The grain line: the line and its two arrowheads as path data, and its ends in the frame of the piece. */
export interface GrainPath {
  d: string;
  /** Lower end, then upper end (the body's top). */
  from: readonly [number, number];
  to: readonly [number, number];
  lenMm: number;
}

/** A piece of the table as SVG data: paths in the frame of the piece, placed by `atMm`. */
export interface PiecePath {
  id: number;
  atMm: readonly [number, number];
  /** Lies turned a quarter on the sheets of a print (A0): the path data is turned by `PatternPiece`, the rest is already. */
  turned?: boolean;
  stale: boolean;
  issue: FlattenIssueKind | null;
  tightPct: number;
  loosePct: number;
  outlineD: string;
  edges: EdgePath[];
  /** Centre of the bounding box of the outline, in the frame of the piece. */
  centre: readonly [number, number];
  /** Width and height of the bounding box of the outline, mm. */
  sizeMm: readonly [number, number];
  /** Where the name goes: a quarter of the way down the grain line, else the centre. */
  nameAt: readonly [number, number];
  /** The cut line as a closed path; `''` until the core sends it. */
  cutD: string;
  /** The notches as separate ticks (`M a L b` each); `''` without. */
  notchD: string;
  grain: GrainPath | null;
  copies: Copies;
  /** Index of the hem stretch that carries the handle (the longest of those the core marks as hems), or `null`. */
  hem: number | null;
  /** Why the core draws the piece without something asked of it, or `null`. */
  refused: PatternRefusal | null;
  /** The other half of a piece on the fold as a closed path (the fold closes it); `''` for a piece not on the fold. */
  unfoldedD: string;
  /** Index of the stretch of the fold that carries the word "piega" (the longest), or `null`. */
  fold: number | null;
}

const r1 = (v: number): string => String(Math.round(v * 10) / 10);

/** `M x y L x y ...` of `count` points from `offset`; `''` for fewer than two points or a span out of the buffer. */
export function pathData(geometry: Float32Array, offset: number, count: number, close = false): string {
  if (count < 2 || (offset + count) * 2 > geometry.length) return '';
  let d = `M${r1(geometry[offset * 2] ?? 0)} ${r1(geometry[offset * 2 + 1] ?? 0)}`;
  const last = close ? count - 1 : count;
  for (let i = 1; i < last; i++) d += `L${r1(geometry[(offset + i) * 2] ?? 0)} ${r1(geometry[(offset + i) * 2 + 1] ?? 0)}`;
  return close ? `${d}Z` : d;
}

export function boxOf(geometry: Float32Array, offset: number, count: number): { centre: [number, number]; size: [number, number] } {
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (let i = offset; i < offset + count; i++) {
    const x = geometry[i * 2] ?? 0;
    const y = geometry[i * 2 + 1] ?? 0;
    if (x < x0) x0 = x;
    if (x > x1) x1 = x;
    if (y < y0) y0 = y;
    if (y > y1) y1 = y;
  }
  return count > 0 ? { centre: [(x0 + x1) / 2, (y0 + y1) / 2], size: [x1 - x0, y1 - y0] } : { centre: [0, 0], size: [0, 0] };
}

/** No text on the table is smaller than this (px). */
export const MIN_TEXT_PX = 12;

/** Font size of a name of `chars` characters on a piece `widthMm` wide at `scale` px/mm: 13 px, smaller to fit, `null` (no name) under 12 px. */
export function nameSize(chars: number, widthMm: number, scale: number): number | null {
  const size = Math.min(13, (widthMm * scale * 0.9) / (Math.max(1, chars) * 0.62));
  return size < MIN_TEXT_PX ? null : Math.round(size * 10) / 10;
}

/** The widest stretch inside the closed path `outlineD` at height `y`, as `[from, to]`, or `null` outside of it. */
export function spanAt(outlineD: string, y: number): [number, number] | null {
  const pts = outlineD.match(/-?[\d.]+ -?[\d.]+/g)?.map((s) => s.split(' ').map(Number)) ?? [];
  const xs: number[] = [];
  pts.forEach(([x0 = 0, y0 = 0], i) => {
    const [x1 = 0, y1 = 0] = pts[(i + 1) % pts.length] ?? [];
    if (y0 <= y !== y1 <= y) xs.push(x0 + ((y - y0) / (y1 - y0)) * (x1 - x0));
  });
  xs.sort((a, b) => a - b);
  let best: [number, number] | null = null;
  for (let i = 0; i + 1 < xs.length; i += 2) {
    const [a, b] = [xs[i] ?? 0, xs[i + 1] ?? 0];
    if (best === null || b - a > best[1] - best[0]) best = [a, b];
  }
  return best;
}

/**
 * A point `dMm` beside `at`, a point of the outline, on the side of the piece: for the letter of a piece whose
 * sewn edge may face any way. `at` itself if the piece is narrower than that all around it.
 */
export function beside(outlineD: string, at: readonly [number, number], dMm: number): [number, number] {
  for (const [dx, dy] of [[0, 1], [0, -1], [1, 0], [-1, 0]] as const) {
    const [x, y] = [at[0] + dx * dMm, at[1] + dy * dMm];
    const span = spanAt(outlineD, y);
    if (span !== null && x >= span[0] && x <= span[1]) return [x, y];
  }
  return [at[0], at[1]];
}

/**
 * Where the name of a piece goes, in its frame: at the height the core gives when the outline is wide enough
 * there for `widthMm`, else the nearest height where it is; the widest one when it fits nowhere.
 */
export function namePlace(piece: Pick<PiecePath, 'outlineD' | 'nameAt' | 'centre' | 'sizeMm' | 'turned'>, widthMm: number, heightMm: number): [number, number] {
  const [ax, ay] = piece.nameAt;
  const half = widthMm / 2;
  const inside = (lo: number, hi: number): number => (hi - lo >= widthMm ? Math.min(hi - half, Math.max(lo + half, ax)) : (lo + hi) / 2);
  const boxed: [number, number] = [inside(piece.centre[0] - piece.sizeMm[0] / 2, piece.centre[0] + piece.sizeMm[0] / 2), ay];
  if (piece.turned === true) return boxed; // the path of a turned piece is not turned yet
  const top = piece.centre[1] - piece.sizeMm[1] / 2;
  const heights = [ay, ...Array.from({ length: 17 }, (_, i) => top + piece.sizeMm[1] * (0.1 + i * 0.05)).sort((a, b) => Math.abs(a - ay) - Math.abs(b - ay))];
  let widest: { room: number; at: [number, number] } | null = null;
  for (const y of heights) {
    const over = spanAt(piece.outlineD, y - heightMm);
    const under = spanAt(piece.outlineD, y + heightMm * 0.3);
    if (over === null || under === null) continue;
    const [lo, hi] = [Math.max(over[0], under[0]), Math.min(over[1], under[1])];
    if (hi - lo >= widthMm) return [inside(lo, hi), y];
    if (hi > lo && (widest === null || hi - lo > widest.room)) widest = { room: hi - lo, at: [(lo + hi) / 2, y] };
  }
  return widest?.at ?? boxed;
}

/** Ticks of the notches: `count` points in pairs, each pair a short line. */
export function ticksData(geometry: Float32Array, offset: number, count: number): string {
  if (count < 2 || (offset + count) * 2 > geometry.length) return '';
  let d = '';
  for (let i = 0; i + 1 < count; i += 2) {
    const a = (offset + i) * 2;
    const b = (offset + i + 1) * 2;
    d += `M${r1(geometry[a] ?? 0)} ${r1(geometry[a + 1] ?? 0)}L${r1(geometry[b] ?? 0)} ${r1(geometry[b + 1] ?? 0)}`;
  }
  return d;
}

type Pt = readonly [number, number];

/** The point at half the length of a polyline and the unit vector to the inside of a piece whose outline runs counterclockwise on the table (y down). */
function middleOf(geometry: Float32Array, offset: number, count: number, atMm?: number): { mid: Pt; inward: Pt; len: number } {
  const at = (i: number): Pt => [geometry[(offset + i) * 2] ?? 0, geometry[(offset + i) * 2 + 1] ?? 0];
  let len = 0;
  for (let i = 1; i < count; i++) len += Math.hypot(at(i)[0] - at(i - 1)[0], at(i)[1] - at(i - 1)[1]);
  let rest = atMm ?? len / 2;
  for (let i = 1; i < count; i++) {
    const a = at(i - 1);
    const b = at(i);
    const seg = Math.hypot(b[0] - a[0], b[1] - a[1]);
    if (rest <= seg || i === count - 1) {
      const t = seg > 0 ? Math.min(1, rest / seg) : 0;
      const k = seg > 0 ? 1 / seg : 0;
      return {
        mid: [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])],
        inward: [(b[1] - a[1]) * k, -(b[0] - a[0]) * k],
        len,
      };
    }
    rest -= seg;
  }
  return { mid: count > 0 ? at(0) : [0, 0], inward: [0, 0], len };
}

/** The point `atMm` along a polyline from its first point, and the unit vector to the inside of its piece there. */
export function pointAlong(geometry: Float32Array, offset: number, count: number, atMm: number): { point: Pt; inward: Pt } {
  const { mid, inward } = middleOf(geometry, offset, count, atMm);
  return { point: mid, inward };
}

/** The two ends of a polyline and the unit vector that leaves it at each (from the first point at least 0.5 mm away). */
function endsOf(geometry: Float32Array, offset: number, count: number): EdgePath['ends'] {
  const at = (i: number): Pt => [geometry[(offset + i) * 2] ?? 0, geometry[(offset + i) * 2 + 1] ?? 0];
  if (count < 2) return { first: [0, 0], firstOut: [0, 0], last: [0, 0], lastOut: [0, 0] };
  const leave = (from: number, step: number): Pt => {
    const a = at(from);
    for (let i = from + step; i >= 0 && i < count; i += step) {
      const b = at(i);
      const d = Math.hypot(a[0] - b[0], a[1] - b[1]);
      if (d >= 0.5) return [(a[0] - b[0]) / d, (a[1] - b[1]) / d];
    }
    return [0, 0];
  };
  return { first: at(0), firstOut: leave(0, 1), last: at(count - 1), lastOut: leave(count - 1, -1) };
}

/**
 * Wave of a gathered edge, as drawn on the table: a drawing in screen pixels, not a length. Its swing
 * and its length are the same at every zoom (`scale` is px per mm), so it reads as a ruffle at a glance
 * and never turns into a dash when the table is zoomed out.
 */
const WAVE_AMPLITUDE_PX = 3.5;
const WAVE_LENGTH_PX = 18;

/** The polyline (x, y pairs) as a path that keeps its ends and course and swings to either side in a whole number of waves. */
export function waveData(pts: Float32Array, scale: number): string {
  const count = pts.length / 2;
  if (count < 2 || !(scale > 0)) return '';
  const at = (i: number): Pt => [pts[i * 2] ?? 0, pts[i * 2 + 1] ?? 0];
  let total = 0;
  for (let i = 1; i < count; i++) total += Math.hypot(at(i)[0] - at(i - 1)[0], at(i)[1] - at(i - 1)[1]);
  if (!(total > 0) || !Number.isFinite(total)) return '';
  const waves = Math.min(2000, Math.max(1, Math.round((total * scale) / WAVE_LENGTH_PX)));
  const amplitude = WAVE_AMPLITUDE_PX / scale;
  const steps = waves * 8;
  let d = '';
  let seg = 1;
  let before = 0;
  for (let k = 0; k <= steps; k++) {
    const s = (total * k) / steps;
    while (seg < count - 1 && before + Math.hypot(at(seg)[0] - at(seg - 1)[0], at(seg)[1] - at(seg - 1)[1]) < s) {
      before += Math.hypot(at(seg)[0] - at(seg - 1)[0], at(seg)[1] - at(seg - 1)[1]);
      seg++;
    }
    const a = at(seg - 1);
    const b = at(seg);
    const len = Math.hypot(b[0] - a[0], b[1] - a[1]);
    const t = len > 0 ? Math.min(1, Math.max(0, (s - before) / len)) : 0;
    const swing = amplitude * Math.sin((2 * Math.PI * k) / 8);
    const nx = len > 0 ? -(b[1] - a[1]) / len : 0;
    const ny = len > 0 ? (b[0] - a[0]) / len : 0;
    d += `${k === 0 ? 'M' : 'L'}${r1(a[0] + t * (b[0] - a[0]) + nx * swing)} ${r1(a[1] + t * (b[1] - a[1]) + ny * swing)}`;
  }
  return d;
}

const ARROW_MM = 9;

/** The grain line as a path with a small arrowhead at each end. */
function grainPath(geometry: Float32Array, span: { offset: number; count: number }): GrainPath | null {
  if (span.count < 2 || (span.offset + 2) * 2 > geometry.length) return null;
  const o = span.offset * 2;
  const from: Pt = [geometry[o] ?? 0, geometry[o + 1] ?? 0];
  const to: Pt = [geometry[o + 2] ?? 0, geometry[o + 3] ?? 0];
  const len = Math.hypot(to[0] - from[0], to[1] - from[1]);
  if (len < 4 * ARROW_MM) return null;
  const ux = (to[0] - from[0]) / len;
  const uy = (to[1] - from[1]) / len;
  const head = (tip: Pt, dir: number): string => {
    const bx = tip[0] - ux * ARROW_MM * dir;
    const by = tip[1] - uy * ARROW_MM * dir;
    const w = ARROW_MM * 0.38;
    return `M${r1(tip[0])} ${r1(tip[1])}L${r1(bx - uy * w)} ${r1(by + ux * w)}L${r1(bx + uy * w)} ${r1(by - ux * w)}Z`;
  };
  const d = `M${r1(from[0])} ${r1(from[1])}L${r1(to[0])} ${r1(to[1])}${head(to, 1)}${head(from, -1)}`;
  return { d, from, to, lenMm: len };
}

/** The hem that carries the handle: of the stretches the core marks as hems, the longest. */
function hemOf(edges: readonly { hem: boolean; lenMm: number }[]): number | null {
  let best: number | null = null;
  edges.forEach((e, i) => {
    if (e.hem && (best === null || e.lenMm > (edges[best]?.lenMm ?? 0))) best = i;
  });
  return best;
}

/** The stretch of the fold that carries the word: of the stretches on the fold, the longest. */
function foldOf(edges: readonly { kind: PatternEdgeKind; lenMm: number }[]): number | null {
  let best: number | null = null;
  edges.forEach((e, i) => {
    if (e.kind === 'fold' && (best === null || e.lenMm > (edges[best]?.lenMm ?? 0))) best = i;
  });
  return best;
}

/** Builds the SVG data of every piece that has an outline. Call it once per `revision`, not per frame. */
export function buildPiecePaths(pattern: Pick<PatternView, 'pieces'>, geometry: Float32Array): PiecePath[] {
  const out: PiecePath[] = [];
  for (const p of pattern.pieces) {
    if (p.outline.count < 3) continue; // not flattened yet
    const middles = p.edges.map((e) => middleOf(geometry, e.span.offset, e.span.count));
    const grain = grainPath(geometry, p.grain);
    const { centre, size } = boxOf(geometry, p.outline.offset, p.outline.count);
    out.push({
      id: p.id,
      atMm: p.atMm,
      stale: p.stale,
      issue: p.issue,
      tightPct: p.tightPct,
      loosePct: p.loosePct,
      outlineD: pathData(geometry, p.outline.offset, p.outline.count, true),
      edges: p.edges.map((e, i) => ({
        index: i,
        curve: e.curve,
        kind: e.kind,
        d: pathData(geometry, e.span.offset, e.span.count),
        lenMm: e.lenMm,
        allowanceMm: e.allowanceMm,
        dropMm: e.dropMm,
        mid: middles[i]?.mid ?? [0, 0],
        inward: middles[i]?.inward ?? [0, 0],
        hem: e.hem,
        spread: e.spread,
        turnDeg: e.turnDeg,
        gather: e.gather,
        asked: e.asked,
        gathered: e.gathered,
        wheelDeg: e.wheelDeg,
        // The core says where an opening can be asked (D119); where one is asked already the handles stay, to take it back to ×1.
        openable: e.opens || e.asked !== null,
        ends: endsOf(geometry, e.span.offset, e.span.count),
        wavePts: e.gather === null ? null : geometry.subarray(e.span.offset * 2, (e.span.offset + e.span.count) * 2),
      })),
      centre,
      sizeMm: size,
      nameAt: grain === null ? centre : [grain.to[0] + (grain.from[0] - grain.to[0]) * 0.28, grain.to[1] + (grain.from[1] - grain.to[1]) * 0.28],
      cutD: pathData(geometry, p.cutLine.offset, p.cutLine.count, true),
      notchD: ticksData(geometry, p.notches.offset, p.notches.count),
      grain,
      copies: p.copies,
      hem: hemOf(p.edges),
      refused: p.refused,
      unfoldedD: p.unfolded.count >= 2 ? `${pathData(geometry, p.unfolded.offset, p.unfolded.count)}Z` : '',
      fold: foldOf(p.edges),
    });
  }
  return out;
}

/** `true` for the issues that are warnings: all but `snug` and `loose`, notes (D45). */
export function isWarning(issue: FlattenIssueKind): boolean {
  return issue !== 'loose' && issue !== 'snug';
}

/**
 * The sentence for a refusal of the core; `dragging` while the user drags a margin or a hem;
 * `shorter`, the drop of the line being dragged up (shorter than at the start of the drag), mm.
 */
export function refusalSentence(
  refused: PatternRefusal,
  dragging: boolean,
  owner?: number,
  pieces: readonly PieceView[] = [],
  shorter: { curve: number; mm: number } | null = null,
): string {
  const { refusal, spreadRefusal, foldRefusal } = strings.table;
  if (refused.type === 'hemCrossing') {
    // Going up out of a length that does not fit: say it is getting shorter, not that it stops.
    if (dragging && shorter !== null && shorter.curve === refused.curve) return refusal.hemShorter(Math.round(shorter.mm));
    // The hem is one value for the whole line: the piece that stops it may be another one.
    if (owner !== undefined && refused.piece !== owner) {
      return (dragging ? refusal.hemHeldBy : refusal.hemCrossingBy)(pieceLabel(pieces, refused.piece));
    }
    return dragging ? refusal.hemHeld : refusal.hemCrossing;
  }
  if (refused.type === 'notOnFold') return foldRefusal[refused.why];
  if (refused.type === 'spreadRefused') {
    // One value for the whole line: the piece that does not bear it may be another one.
    return spreadRefusal[refused.why](owner !== undefined && refused.piece !== owner ? pieceLabel(pieces, refused.piece) : null);
  }
  return refusal[refused.type];
}

/**
 * The edges that light up with the selected edge (D41): on its piece every stretch along its line,
 * and on the other side of each of its seams the stretch it is sewn to (the "companion"). By piece,
 * the indices of its edges; empty without an edge selected.
 */
export function litEdges(pattern: Pick<PatternView, 'pieces' | 'seams'> | null, selection: SelectionView | null): Map<number, number[]> {
  const out = new Map<number, number[]>();
  if (pattern === null || selection?.type !== 'edge') return out;
  const add = (piece: number, edge: number): void => {
    const list = out.get(piece) ?? [];
    if (!list.includes(edge)) list.push(edge);
    out.set(piece, list);
  };
  const piece = pattern.pieces.find((p) => p.id === selection.piece);
  piece?.edges.forEach((e, i) => {
    if (e.curve !== selection.curve) return;
    if (e.kind !== 'dart') add(selection.piece, i);
    for (const seam of pattern.seams) {
      const k = seam.sides.findIndex((s) => s.piece === selection.piece && s.edge === i);
      const other = k < 0 ? undefined : seam.sides[1 - k];
      if (other !== undefined) add(other.piece, other.edge);
    }
  });
  return out;
}

/** The letter of a seam: 0 is A, 25 is Z, 26 is AA (as the core counts them). */
export function letterOf(label: number): string {
  let n = Math.max(0, Math.floor(label));
  let out = '';
  do {
    out = String.fromCharCode(65 + (n % 26)) + out;
    n = Math.floor(n / 26) - 1;
  } while (n >= 0);
  return out;
}

/** A length in mm for a sentence: one decimal under 10 mm ("3.2"), whole above; "3" and not "3.0". */
export function mmText(mm: number): string {
  const v = Math.abs(mm);
  if (v >= 10) return String(Math.round(v));
  return fmt.num(Math.round(v * 10) / 10);
}

/** A seam whose sides differ enough to be told: the core leaves `diffMm` `null` under its tolerance, and the UI does not repeat it. */
export const seamIsOff = (seam: Pick<SeamView, 'diffMm'>): boolean => seam.diffMm !== null;

/** A letter on an edge of the table, placed in table mm with an offset in px (the text keeps its size when zoomed). */
export interface SeamLabel {
  key: string;
  piece: number;
  letter: string;
  /** With the difference in mm when the seam is off and the edge is long enough to hold it. */
  text: string;
  off: boolean;
  /** The side of the seam that is longer on purpose and is gathered (or eased) onto the other. */
  gathered: boolean;
  /** Anchor in table mm. */
  x: number;
  y: number;
  /** Offset from the anchor, px, towards the inside of the piece. */
  dx: number;
  dy: number;
  anchor: 'start' | 'middle' | 'end';
  size: number;
}

/**
 * One label per side of every seam: the same letter on both edges (a smaller one on the two lips of a
 * dart), inside the piece beside the contour, never over it. An edge too short on screen for the
 * letter gets a smaller one, and none if it is shorter still. The difference in mm is written next
 * to the letter only when the edge is long enough for it; the status line always says it.
 */
export function seamLabels(seams: readonly SeamView[], paths: readonly PiecePath[], scale: number): SeamLabel[] {
  const out: SeamLabel[] = [];
  for (const seam of seams) {
    seam.sides.forEach((side, k) => {
      const label = edgeLabel(paths, side, scale, { key: `${seam.label}-${k}`, label: seam.label, dart: seam.kind === 'dart', diffMm: seam.diffMm, sewnMm: seam.sewnMm[k] });
      if (label !== null) out.push(label);
    });
  }
  return out;
}

/** The letter on one edge of a piece; `null` if the edge is not on the table or too short on screen. */
export function edgeLabel(
  paths: readonly PiecePath[],
  side: { piece: number; edge: number },
  scale: number,
  of: { key: string; label: number; dart: boolean; diffMm: number | null; sewnMm: number | undefined },
): SeamLabel | null {
  const piece = paths.find((p) => p.id === side.piece);
  const edge = piece?.edges[side.edge];
  if (piece === undefined || edge === undefined) return null;
  const px = edge.lenMm * scale;
  if (px < 24) return null;
  const size = of.dart || px < 50 ? MIN_TEXT_PX : 13;
  const letter = letterOf(of.label);
  const off = seamIsOff(of);
  const gathered = edge.gather !== null && of.sewnMm !== undefined;
  // The side gathered says so with the two lengths, when the edge is long enough for it.
  const text =
    gathered && px >= 250
      ? `${letter} · ${gatherText({ fromMm: edge.lenMm, toMm: of.sewnMm ?? 0, ease: edge.gather?.ease ?? false })}`
      : off && px >= 110 && of.diffMm !== null
        ? `${letter} · ${mmText(of.diffMm)} mm`
        : letter;
  const [ix, iy] = edge.inward;
  const sideways = Math.abs(ix) >= Math.abs(iy);
  const gap = size * 0.7;
  return {
    key: of.key,
    piece: piece.id,
    letter,
    text,
    off,
    gathered,
    x: piece.atMm[0] + edge.mid[0],
    y: piece.atMm[1] + edge.mid[1],
    dx: sideways ? ix * (gap + 3) : ix * (gap + 5),
    dy: sideways ? iy * (gap + 3) : iy * (gap + 5),
    anchor: sideways ? (ix > 0 ? 'start' : 'end') : 'middle',
    size,
  };
}

/** A rectangle on screen, px: `[left, top, right, bottom]`. */
export type ScreenRect = readonly [number, number, number, number];

/** The rectangle a label takes on screen at `scale` px/mm (bold text: 0.7 em a letter, a pixel of stroke around). */
export function labelRect(l: Pick<SeamLabel, 'x' | 'y' | 'dx' | 'dy' | 'anchor' | 'size' | 'text'>, scale: number): ScreenRect {
  const w = l.text.length * l.size * 0.7 + 2;
  const h = l.size * 1.2 + 2;
  const cx = l.x * scale + l.dx;
  const cy = l.y * scale + l.dy;
  const left = l.anchor === 'start' ? cx : l.anchor === 'end' ? cx - w : cx - w / 2;
  return [left, cy - h / 2, left + w, cy + h / 2];
}

/** Two rectangles closer than `gap` px (or overlapping). */
export function rectsTouch(a: ScreenRect, b: ScreenRect, gap = 3): boolean {
  return a[0] < b[2] + gap && b[0] < a[2] + gap && a[1] < b[3] + gap && b[1] < a[3] + gap;
}

/**
 * Thins the letters so that no two touch at this zoom: the letters of the selected seam first, then
 * the ones that are off, then the ones on the longer edges; a letter that touches one already kept
 * is dropped, as is one that touches an `obstacle` (the name of a piece, on screen). Only how the table is drawn, not the garment: the status line and the selection still
 * name every seam. Keeps the order of `labels`.
 */
export function thinLabels(
  labels: readonly SeamLabel[],
  scale: number,
  selectedLetters: ReadonlySet<string> = new Set(),
  obstacles: readonly ScreenRect[] = [],
): SeamLabel[] {
  const rank = (l: SeamLabel): number => (selectedLetters.has(l.letter) ? 2 : l.off ? 1 : 0);
  const order = labels
    .map((l, i) => ({ l, i, rect: labelRect(l, scale) }))
    .sort((a, b) => rank(b.l) - rank(a.l) || b.l.size - a.l.size || a.i - b.i);
  const kept: { i: number; rect: ScreenRect }[] = [];
  for (const c of order) {
    if (obstacles.some((o) => rectsTouch(o, c.rect, 1)) || kept.some((k) => rectsTouch(k.rect, c.rect))) continue;
    kept.push(c);
  }
  return kept.sort((a, b) => a.i - b.i).map((k) => labels[k.i]!);
}

/** The letters of the seams the selected edge belongs to (none without an edge selected). */
export function selectedLetters(pattern: Pick<PatternView, 'pieces' | 'seams'> | null, selection: SelectionView | null): Set<string> {
  const out = new Set<string>();
  if (pattern === null || selection?.type !== 'edge') return out;
  const piece = pattern.pieces.find((p) => p.id === selection.piece);
  piece?.edges.forEach((e, i) => {
    if (e.curve !== selection.curve) return;
    for (const seam of pattern.seams) if (seam.sides.some((s) => s.piece === selection.piece && s.edge === i)) out.add(letterOf(seam.label));
  });
  return out;
}

/**
 * The line under the title for the selected edge, "Cucitura A · 220 mm · margine 10 mm": its kind (the
 * letter of its seam, the hem, a free edge), the length of the edge and its margin; `null` without an
 * edge selected. Of a hem lengthened, how much.
 */
export function edgeReadout(
  pattern: Pick<PatternView, 'pieces' | 'seams' | 'laps' | 'elastics' | 'elasticEdges'>,
  paths: readonly PiecePath[],
  selection: SelectionView | null,
): string | null {
  if (selection?.type !== 'edge') return null;
  const piece = pattern.pieces.find((p) => p.id === selection.piece);
  const edges = piece?.edges.map((e, i) => ({ e, i })).filter(({ e }) => e.curve === selection.curve) ?? [];
  if (edges.length === 0) return null;
  const letterOfEdge = (index: number): string | null => {
    const seam = pattern.seams.find((q) => q.sides.some((s) => s.piece === selection.piece && s.edge === index));
    return seam === undefined ? null : letterOf(seam.label);
  };
  const first = edges.find(({ e }) => e.kind !== 'dart') ?? edges[0];
  if (first === undefined) return null;
  const letter = letterOfEdge(first.i);
  const isHem = edges.some(({ e }) => e.hem);
  // The core selects the whole line on this piece: every stretch of it that is a seam gives its letter.
  const letters = [...new Set(edges.filter(({ e }) => e.kind !== 'dart').map(({ i }) => letterOfEdge(i)).filter((l): l is string => l !== null))];
  const name = isHem
    ? strings.table.hemName
    : first.e.kind === 'fold'
      ? strings.table.foldName
      : first.e.kind === 'centreOpen'
        ? // Buttoned is open to the core: the lap says it is not left so.
          pattern.laps?.some((l) => l.piece === selection.piece && l.edge === first.i)
          ? strings.table.centreButtonsName
          : strings.table.centreOpenName
        : first.e.kind === 'dart'
      ? strings.table.dartName(letter ?? '')
      : letters.length > 0
        ? strings.table.seamName(letters)
        : strings.table.freeName;
  const length = edges.reduce((sum, { e }) => sum + (e.kind === 'dart' ? 0 : e.lenMm), 0) || first.e.lenMm;
  // In centimetres and with what the edge does, for who has a tape measure and no words of pattern making.
  const parts = [name.trim(), fmt.cm(length)];
  if (first.e.kind !== 'dart' && first.e.kind !== 'fold') parts.push(strings.table.allowance(fmt.cm(first.e.allowanceMm)));
  if (isHem && first.e.dropMm > 0) parts.push(strings.table.hemDrop(fmt.cm(first.e.dropMm)));
  // What an elastic opens and draws in is the sentence of its row.
  if (elasticOn(pattern, selection.curve) === null) parts.push(...spreadParts(edges.map(({ e }) => e), isHem, spreadRefusedOn(pattern.pieces, selection.curve)));
  return parts.join(' · ');
}

/** The grip of a hem is this far from its line, and this wide with its ring, px on screen. */
const HEM_GRIP_OFF_PX = 22;
const HEM_GRIP_R_PX = 14;

/**
 * Where the grip of a hem goes, mm on the table: just outside the hem line, or just inside it where outside it would
 * cover the name of a piece (`names`, px on screen): the pieces laid on the sheets lie close to one another. `null`
 * for a piece without a hem.
 */
export function hemGripAt(piece: Pick<PiecePath, 'atMm' | 'edges' | 'hem'>, scale: number, names: readonly ScreenRect[] = []): [number, number] | null {
  const hem = piece.hem === null ? undefined : piece.edges[piece.hem];
  if (hem === undefined) return null;
  const at = (side: 1 | -1): [number, number] => [piece.atMm[0] + hem.mid[0] - (side * hem.inward[0] * HEM_GRIP_OFF_PX) / scale, piece.atMm[1] + hem.mid[1] - (side * hem.inward[1] * HEM_GRIP_OFF_PX) / scale];
  const covers = ([x, y]: [number, number]) => names.some((r) => rectsTouch([x * scale - HEM_GRIP_R_PX, y * scale - HEM_GRIP_R_PX, x * scale + HEM_GRIP_R_PX, y * scale + HEM_GRIP_R_PX], r, 0));
  const outside = at(1);
  if (!covers(outside)) return outside;
  const inside = at(-1);
  return covers(inside) ? outside : inside;
}

/** A ratio for a sentence, one decimal ("1.6", "2.0"), two when one would round it to 1 ("1.05"). */
export function ratioText(ratio: number): string {
  const hundredths = Math.round(ratio * 100);
  return ratio < 1.1 && hundredths % 10 !== 0 ? fmt.num(hundredths / 100, 2) : fmt.num(Math.round(ratio * 10) / 10, 1);
}

/** The turn of the whole garment (`wheelDeg`) is named within this many degrees of a quarter, a half, three quarters, a full wheel. */
const WHEEL_TOL_DEG = 1;

/** The name a garment's turn has for whoever sews, "mezza ruota"; `null` at any other value (the degrees of the piece are said anyway). */
export function wheelName(wheelDeg: number): string | null {
  for (const [deg, name] of Object.entries(strings.table.wheel)) if (Math.abs(wheelDeg - Number(deg)) <= WHEEL_TOL_DEG) return name;
  return null;
}

/** The line "arricciare da 420 a 280 mm" ("molleggiare da ..." when the core says `ease`) of a gathered stretch. */
export function gatherText(gather: GatherView): string {
  const say = gather.ease ? strings.table.easeFrom : strings.table.gatherFrom;
  return say(Math.round(gather.fromMm), Math.round(gather.toMm));
}

/** Degrees for a sentence: whole when they are within a twentieth of one, else one decimal ("22.5", "45"). */
export function degText(deg: number): string {
  return fmt.num(Math.round(deg * 10) / 10);
}

/** What an opening that does not fit was asked: "×4,2 · non entra", "ventaglio 90° · non entra". */
export function askedText(asked: SpreadAsk): string {
  const what = asked.type === 'ratio' ? `×${ratioText(asked.ratio)}` : strings.table.fan(degText(asked.deg));
  return strings.table.notFit(what);
}

/** The opening of `curve` is refused by a piece: one value for the whole line, so it is for all its stretches. */
export function spreadRefusedOn(pieces: readonly Pick<PatternPieceView, 'refused'>[], curve: number): boolean {
  return pieces.some((p) => p.refused?.type === 'spreadRefused' && p.refused.curve === curve);
}

/**
 * What the readout of an opened edge adds: "si apre di 31 cm (×2,0)" (what the stretches gained over their length before), on a
 * hem the fan of the piece in degrees and the name the garment's turn has, "a ventaglio di 45° · mezza ruota", and the gathering.
 * Nothing at ×1; a refused opening says what was asked and that it does not fit.
 */
export function spreadParts(
  edges: readonly Pick<EdgePath, 'kind' | 'lenMm' | 'spread' | 'turnDeg' | 'gather' | 'asked' | 'wheelDeg'>[],
  isHem: boolean,
  refused = false,
): string[] {
  const asked = edges.find((e) => e.kind !== 'dart' && e.asked !== null)?.asked;
  if (refused && asked != null) return [askedText(asked)];
  const opened = edges.filter((e) => e.kind !== 'dart' && e.spread > 1);
  if (opened.length === 0) return [];
  const ratio = Math.max(...opened.map((e) => e.spread));
  const added = opened.reduce((sum, e) => sum + (e.lenMm - e.lenMm / e.spread), 0);
  const parts = [strings.table.spreadOpens(fmt.cm(added), ratioText(ratio))];
  const turn = Math.max(...opened.map((e) => e.turnDeg));
  if (isHem && turn > 0) {
    parts.push(strings.table.fan(degText(turn)));
    const name = wheelName(Math.max(...opened.map((e) => e.wheelDeg)));
    if (name !== null) parts.push(name);
  }
  const gather = opened.find((e) => e.gather !== null)?.gather;
  if (gather != null) parts.push((gather.ease ? strings.table.eases : strings.table.gathers)(fmt.num(Math.round(gather.fromMm) / 10), fmt.cm(gather.toMm)));
  return parts;
}

/** One handle of the opening of the selected edge: where it sits (in the frame of the piece) and which way the edge leaves there. */
export interface SpreadHandle {
  piece: number;
  curve: number;
  end: EdgeEnd;
  at: readonly [number, number];
  out: readonly [number, number];
}

/**
 * The two handles of the selected edge: at the first point of its first stretch that can be opened and at the last point of its
 * last one (what `end: first | last` of the target names); none if no stretch of the line can be opened or the piece is being
 * updated.
 */
export function spreadHandles(piece: PiecePath | undefined, curve: number | null): SpreadHandle[] {
  if (piece === undefined || curve === null || piece.stale) return [];
  const stretches = piece.edges.filter((e) => e.curve === curve && e.openable);
  const first = stretches[0];
  const last = stretches[stretches.length - 1];
  if (first === undefined || last === undefined) return [];
  return [
    { piece: piece.id, curve, end: 'first', at: first.ends.first, out: first.ends.firstOut },
    { piece: piece.id, curve, end: 'last', at: last.ends.last, out: last.ends.lastOut },
  ];
}

/**
 * The state of the "Arriccia" switch for the selected edge: only a free stretch has one, and it is offered when the switch is on
 * (even at ×1 or while the opening is refused, so it can be turned off), when the edge is opened, or when an opening is asked of
 * it; `on` is the switch as the document has it (`gathered`).
 */
export function gatherChoice(pattern: Pick<PatternView, 'pieces'> | null, selection: SelectionView | null): { piece: number; curve: number; on: boolean } | null {
  if (pattern === null || selection?.type !== 'edge') return null;
  const piece = pattern.pieces.find((p) => p.id === selection.piece);
  const edges = piece?.edges.filter((e) => e.curve === selection.curve && e.kind === 'free') ?? [];
  if (edges.length === 0 || !edges.some((e) => e.gathered || e.spread > 1 || e.asked !== null)) return null;
  return { piece: selection.piece, curve: selection.curve, on: edges.some((e) => e.gathered) };
}

/** "tira del 3%, abbonda del 6%" for the selected piece; `''` when both are under 1%. */
export function strainText(piece: Pick<PatternPieceView, 'tightPct' | 'loosePct'>): string {
  const worthSaying = (pct: number) => (pct >= 1 ? Math.round(pct) : null);
  return strings.table.strain(worthSaying(piece.tightPct), worthSaying(piece.loosePct));
}

export interface StatusLine {
  text: string;
  tone: 'warn' | 'info';
}

/** A sentence ends with one full stop, whatever it is made of. */
export const sentence = (text: string): string => (/[.…!?]$/.test(text) ? text : `${text}.`);

/**
 * The line under the table: what the core could not do (a hem that does not fit, a piece without a
 * cut line), then the warning of the selected piece, then the warning of any
 * piece, then "updating" while a piece is stale, then the note (`snug` or `loose`) of a piece, selected
 * first, then how much the selected piece is short or has to spare. `null` when everything is
 * fine.
 */
export function statusLine(
  pattern: readonly PatternPieceView[],
  pieces: readonly PieceView[],
  selection: SelectionView | null,
  seams: readonly SeamView[] = [],
  dragging = false,
  shorter: { curve: number; mm: number } | null = null,
): StatusLine | null {
  const selectedId = selection?.type === 'piece' ? selection.id : selection?.type === 'edge' ? selection.piece : null;
  const ordered = [...pattern].sort((a, b) => Number(b.id === selectedId) - Number(a.id === selectedId));
  const say = (p: PatternPieceView, text: string): string => {
    // A `snug` text already says how much it pulls: only what it has to spare is added, when that is much. It is
    // somewhere else on the piece, and the text ends with what to do: a sentence of its own, not a bracket after it.
    const snug = p.issue === 'snug';
    const words = text.replace('{n}', String(Math.round(p.tightPct)));
    if (snug) return `${sentence(`${pieceLabel(pieces, p.id)}: ${words}`)}${p.id === selectedId && p.loosePct > 10 ? ` ${strings.table.spareElsewhere(Math.round(p.loosePct))}` : ''}`;
    const t = p.id !== selectedId ? '' : strainText(p);
    return sentence(`${pieceLabel(pieces, p.id)}: ${t === '' ? words : `${words.replace(/\.$/, '')} (${t})`}`);
  };
  // What the core could not do comes first: it is what the user is doing now.
  const refused = refusedPiece(pattern, selection);
  if (refused?.refused != null) return { text: sentence(`${pieceLabel(pieces, refused.id)}: ${refusalSentence(refused.refused, dragging, refused.id, pieces, shorter)}`), tone: 'warn' };
  const bad = ordered.find((p) => p.issue !== null && isWarning(p.issue));
  if (bad?.issue != null) return { text: say(bad, strings.table.issue[bad.issue]), tone: 'warn' };
  const mine = (s: SeamView): boolean => s.sides.some((side) => side.piece === selectedId);
  const off = seams.filter(seamIsOff).sort((a, b) => Number(mine(b)) - Number(mine(a)))[0];
  if (off?.diffMm != null) return { text: sentence(strings.table.seamDiff(mmText(off.diffMm))), tone: 'warn' };
  if (pattern.some((p) => p.stale)) return { text: strings.table.stale, tone: 'info' };
  const note = ordered.find((p) => p.issue === 'snug' || p.issue === 'loose');
  if (note?.issue != null) return { text: say(note, strings.table.issue[note.issue]), tone: 'info' };
  const sel = pattern.find((p) => p.id === selectedId);
  if (sel !== undefined) {
    const t = strainText(sel);
    if (t !== '') return { text: `${pieceLabel(pieces, sel.id)}: ${strings.table.strainOnBody(t)}`, tone: 'info' };
  }
  return null;
}

/** The piece the status line says a refusal of: the selected one if refused, else the first refused. */
export function refusedPiece(pattern: readonly PatternPieceView[], selection: SelectionView | null): PatternPieceView | undefined {
  const selected = selection?.type === 'piece' ? selection.id : selection?.type === 'edge' ? selection.piece : null;
  return pattern.find((p) => p.id === selected && p.refused !== null) ?? pattern.find((p) => p.refused !== null);
}

/** Whether the table refuses `piece` on the fold (`notOnFold`): what «Cuci il centro» puts right. */
export function offTheFold(piece: Pick<PatternPieceView, 'refused'> | undefined): boolean {
  return piece?.refused?.type === 'notOnFold';
}

/** Where the sentence of a refusal on the fold stands, with its button: one place on the screen at a time. */
export type FoldPlace = 'print' | 'ready' | 'table' | 'worn';

/**
 * The print bar while it is open and says it, else the "Manca" line, else the status of the table; outside the
 * Cartamodello, where none of the three is shown, under "Addosso".
 */
export function foldPlace(mode: Mode, pattern: Pick<PatternView, 'pages'> | null, guide: Pick<GuideView, 'missing'> | null): FoldPlace {
  if (mode !== 'pattern') return 'worn';
  if (pattern?.pages?.blocked?.type === 'notOnFold') return 'print';
  const why = guide?.missing?.why;
  return why?.type === 'blocked' && why.why.type === 'notOnFold' ? 'ready' : 'table';
}

/** Colour of a piece on the table (the same as on the body); grey for a piece the list does not know. */
export function pieceColor(pieces: readonly PieceView[], id: number): string {
  const p = pieces.find((q) => q.id === id);
  return p === undefined ? '#9a9aa5' : cssColor(p.color);
}

/**
 * Memo of {@link buildPiecePaths}: the same array while `revision` and the buffer object are the
 * same, a rebuilt one as soon as either changes.
 */
export function createPathMemo(build: typeof buildPiecePaths = buildPiecePaths): (pattern: PatternView, geometry: Float32Array) => PiecePath[] {
  let key: { revision: number; geometry: Float32Array } | null = null;
  let value: PiecePath[] = [];
  return (pattern, geometry) => {
    if (key === null || key.revision !== pattern.revision || key.geometry !== geometry) {
      value = build(pattern, geometry);
      key = { revision: pattern.revision, geometry };
    }
    return value;
  };
}

/** The ways to cut a centre that are a word alone: buttons have their diameter beside. */
export type CentreName = Extract<CentreKind, string>;

const CENTRE_OF_KIND: Partial<Record<PatternEdgeKind, CentreName>> = { fold: 'fold', centreSeam: 'seam', centreOpen: 'open' };

/** The centre edge the row of the edge offers the three chips for: the piece, the centre (`setEdgeCentre` takes it) and how it is cut now. */
export interface CentreChoice {
  piece: number;
  centre: number;
  current: CentreName | 'buttons';
  /** The diameter of the buttons, mm, and why they are not there; only with `current` = `buttons`. */
  buttonMm?: number;
  problem?: LapProblem | null;
}

/**
 * The three chips Piega / Cucitura / Aperto are for a selected edge that runs along a centre of
 * the body (`edge.centre`, not `curve`: a line of the user may run there); `null` for any other.
 */
export function centreChoice(pattern: Pick<PatternView, 'pieces' | 'laps'> | null, selection: SelectionView | null): CentreChoice | null {
  if (pattern === null || selection?.type !== 'edge') return null;
  const piece = pattern.pieces.find((p) => p.id === selection.piece);
  const edge = piece?.edges.find((e) => e.curve === selection.curve && e.centre !== null && CENTRE_OF_KIND[e.kind] !== undefined);
  const current = edge === undefined ? undefined : CENTRE_OF_KIND[edge.kind];
  if (edge?.centre == null || current === undefined) return null;
  // A buttoned centre is open to all else: the lap says it is buttoned.
  const index = piece?.edges.indexOf(edge);
  const lap = pattern.laps?.find((l) => l.piece === selection.piece && l.edge === index);
  if (lap !== undefined) return { piece: selection.piece, centre: edge.centre, current: 'buttons', buttonMm: lap.buttonMm, problem: lap.problem };
  return { piece: selection.piece, centre: edge.centre, current };
}

/**
 * The centre edge to look at when a piece cannot lie on the fold: one on the fold, the centre back
 * first (the front is the one that stays), else any centre; `null` without one.
 */
export function foldEdgeToFix(piece: Pick<PatternPieceView, 'edges'> | undefined): { curve: number } | null {
  const centres = piece?.edges.filter((e) => e.centre !== null) ?? [];
  const e = centres.find((q) => q.kind === 'fold' && q.centre === CENTRE_BACK) ?? centres.find((q) => q.kind === 'fold') ?? centres[0];
  return e === undefined ? null : { curve: e.curve };
}

/** Where the word "piega" goes, in table mm: beside the middle of the longest stretch of the fold, on the side of the other half (the grain line and its word are on the side of the piece); `null` when the fold is too short on screen to carry it (under 90 px) or there is none. */
export function foldLabelOf(piece: Pick<PiecePath, 'fold' | 'edges' | 'atMm'>, scale: number): [number, number] | null {
  const e = piece.fold === null ? undefined : piece.edges[piece.fold];
  if (e === undefined || e.lenMm * scale < 90) return null;
  const off = 11 / scale;
  return [piece.atMm[0] + e.mid[0] - e.inward[0] * off, piece.atMm[1] + e.mid[1] - e.inward[1] * off];
}
