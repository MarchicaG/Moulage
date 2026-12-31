import type { BandEdgeView, BandView, Command, ExtraKind, ExtraPieceView, GestureId, PagesView, PatternView, SelectionView } from '../generated';
import { fmt } from '../i18n';
import { strings } from '../strings';
import { elasticOn } from './elasticLogic';
import { boxOf, edgeLabel, letterOf, pathData, ticksData, type PiecePath, type SeamLabel } from './patternLogic';

/**
 * The waistband as the UI says and draws it (M8-T18). The core decides which lines are the waist, whether a
 * band holds there and what is cut (`PatternView.waist`, `bands`, `extras`): here are only its words, the
 * gesture of its height and the paths of its piece.
 */

/** The height of a band just put, mm. */
export const FIRST_BAND_MM = 40;

/** What the switch "Cinturino" shows; `null` when the line selected is not one for it. */
export interface BandState {
  /** The line of the band: another one of the same border may be the one selected. */
  curve: number;
  on: boolean;
  /** Of the band that is there, or the one a tap puts. */
  heightMm: number;
  /** The band holds: its height can be dragged. */
  holds: boolean;
  help: string;
  tone: 'info' | 'warn';
}

/** "4 cm", "4.5 cm". */
export function bandHeight(mm: number): string {
  return strings.band.height.replace('{n}', fmt.num(Math.round(mm) / 10));
}

function bandHelp(band: BandView): Pick<BandState, 'help' | 'tone'> {
  if (band.problem !== null) return { help: strings.band.problem[band.problem], tone: 'warn' };
  if (band.betterShaped) return { help: strings.band.shaped, tone: 'warn' };
  const text = band.overlapMm > 0 ? strings.band.overlap : strings.band.on;
  const cm = (mm: number) => String(Math.round(mm / 10));
  return { help: text.replace('{n}', cm(band.ringMm)).replace('{m}', cm(band.overlapMm)), tone: 'info' };
}

type Table = Pick<PatternView, 'pieces' | 'bands' | 'bandEdges' | 'waist' | 'entry'> & Partial<Pick<PatternView, 'elastics' | 'elasticEdges'>>;

/**
 * Of the line selected, on the table or on the body: its band, or that of the border it is part of, or the
 * offer of one. Offered on the waist the core names; if it cannot tell the borders (half a garment) on any
 * free edge that is no hem, and the core says why it does not hold.
 */
export function bandState(pattern: Table | null, selection: SelectionView | null): BandState | null {
  if (pattern === null) return null;
  const curve = selection?.type === 'edge' ? selection.curve : selection?.type === 'curve' ? selection.id : null;
  if (curve === null) return null;
  const bands = pattern.bands ?? [];
  const along = (pattern.bandEdges ?? []).find((e) => pattern.pieces.find((p) => p.id === e.piece)?.edges[e.edge]?.curve === curve);
  const band = bands.find((b) => b.curve === curve) ?? (along === undefined ? undefined : bands[along.band]);
  // Both in the document: the elastic is what holds, and a tap changes them over.
  const held = elasticOn(pattern, curve) !== null;
  if (band !== undefined && !(held && band.problem === 'taken')) return { curve: band.curve, on: true, heightMm: band.heightMm, holds: band.problem === null, ...bandHelp(band) };
  const told = pattern.entry !== undefined && pattern.entry.verdict !== 'unknown';
  const free = () => pattern.pieces.some((p) => p.edges.some((e) => e.curve === curve && e.kind === 'free' && !e.hem));
  if (band === undefined && !(pattern.waist?.includes(curve) ?? false) && (told || !free())) return null;
  return { curve: band?.curve ?? curve, on: false, heightMm: FIRST_BAND_MM, holds: false, help: held ? `${strings.band.offer} ${strings.elastic.instead}` : strings.band.offer, tone: 'info' };
}

/** The edits of a band, or the commands of a cuff or of an elastic: a tap is one gesture, and so is a drag of the height, one edit per step. */
export class BandGesture {
  private open: GestureId | null = null;
  constructor(
    private readonly newGesture: () => GestureId,
    private readonly emit: (cmd: Command) => void,
    private readonly type: 'setBand' | 'setCuff' | 'setElastic' = 'setBand',
  ) {}
  change(curve: number, mm: number | null): void {
    this.open ??= this.newGesture();
    // The core moves the end of the sleeve with its cuff, and takes the zip off with an elastic: a command, not an edit alone.
    this.emit(this.type !== 'setBand' ? { type: this.type, curve, mm, gesture: this.open } : { type: 'edit', edit: { type: 'setBand', curve, mm }, gesture: this.open });
  }
  close(): void {
    const gesture = this.open;
    if (gesture === null) return;
    this.open = null;
    this.emit({ type: 'endGesture', gesture });
  }
}

/** A piece of `extras` as SVG data, in its frame. */
export interface ExtraPath {
  key: string;
  kind: ExtraKind;
  atMm: readonly [number, number];
  turned: boolean;
  name: string;
  outlineD: string;
  cutD: string;
  foldD: string;
  /** The two ends of that line; `null` without one. */
  fold: readonly [readonly [number, number], readonly [number, number]] | null;
  grainD: string;
  notchD: string;
  /** The middle of the piece and its size, mm. */
  centre: readonly [number, number];
  sizeMm: readonly [number, number];
  /** Its letter, and the middle of the edge it is on. */
  letter: string;
  letterAt: readonly [number, number];
  /** An edge of the garment it is sewn to: a tap on the band selects it. */
  sewnTo: { piece: number; curve: number } | null;
}

type Sewn = Pick<PatternView, 'pieces' | 'extras' | 'bandEdges' | 'facingEdges' | 'collarEdges' | 'cuffEdges' | 'pocketEdges' | 'laps' | 'flies' | 'closureEdges' | 'flounceEdges' | 'elasticEdges'>;

/** The edge of the garment an extra is sewn to: its `band` is an index in the list of its own kind. */
function sewnSide(pattern: Sewn | null, { kind, band }: Pick<ExtraPieceView, 'kind' | 'band'>): { piece: number; edge: number } | undefined {
  switch (kind) {
    case 'waistband':
      return pattern?.bandEdges?.find((e) => e.band === band);
    case 'casing':
      return pattern?.elasticEdges?.find((e) => e.band === band);
    case 'facing':
      return pattern?.facingEdges?.find((e) => e.band === band);
    case 'flounce':
      return pattern?.flounceEdges?.find((e) => e.band === band);
    // The collar is sewn to its stand: a tap on either is a tap on the neckline.
    case 'collarStand':
    case 'collar':
      return pattern?.collarEdges?.find((e) => e.band === band);
    case 'cuff':
      return pattern?.cuffEdges?.find((e) => e.band === band);
    case 'pocket':
      return pattern?.pocketEdges?.find((e) => e.closure === band);
    // The lap of its centre.
    case 'frontFacing':
      return pattern?.laps?.[band];
    // The centre of the front its topstitching is drawn on.
    case 'flyFacing':
    case 'flyShield': {
      const fly = pattern?.flies?.[band];
      return pattern?.closureEdges?.find((e) => e.closure === fly?.closure && e.piece === fly.piece);
    }
  }
}

export function extraPaths(pattern: Sewn | null, geometry: Float32Array, pages: Pick<PagesView, 'extras'> | null): ExtraPath[] {
  return (pattern?.extras ?? []).map((x, i) => {
    const on = pages?.extras?.find((s) => s.extra === i);
    const { centre, size } = boxOf(geometry, x.outline.offset, x.outline.count);
    const side = sewnSide(pattern, x);
    const curve = pattern?.pieces.find((p) => p.id === side?.piece)?.edges[side?.edge ?? -1]?.curve;
    return {
      key: `${x.kind}-${x.band}-${x.part}`,
      kind: x.kind,
      atMm: on?.atMm ?? x.atMm,
      turned: on?.turned ?? false,
      name: x.name,
      outlineD: pathData(geometry, x.outline.offset, x.outline.count, true),
      cutD: pathData(geometry, x.cutLine.offset, x.cutLine.count, true),
      foldD: pathData(geometry, x.fold.offset, x.fold.count),
      fold: x.fold.count < 2 ? null : [pointAt(geometry, x.fold.offset), pointAt(geometry, x.fold.offset + 1)],
      grainD: pathData(geometry, x.grain.offset, x.grain.count),
      notchD: ticksData(geometry, x.notches.offset, x.notches.count),
      centre,
      sizeMm: size,
      letter: letterOf(x.label),
      letterAt: x.letterMm,
      sewnTo: side === undefined || curve === undefined ? null : { piece: side.piece, curve },
    };
  });
}

const pointAt = (geometry: Float32Array, i: number): [number, number] => [geometry[2 * i] ?? 0, geometry[2 * i + 1] ?? 0];

/** Where the word "piega" of a facing goes, in the frame of the piece: beside the middle of the fold, off the piece, as on the pieces of the garment (`foldLabelOf`); `null` without a fold, or when it is shorter on screen than the word. */
export function facingFoldLabel(piece: Pick<ExtraPath, 'fold' | 'centre'>, scale: number): [number, number] | null {
  if (piece.fold === null) return null;
  const [[ax, ay], [bx, by]] = piece.fold;
  const len = Math.hypot(bx - ax, by - ay);
  if (len * scale < 36) return null;
  const [mx, my] = [(ax + bx) / 2, (ay + by) / 2];
  const [nx, ny] = [(by - ay) / len, (ax - bx) / len];
  const off = ((piece.centre[0] - mx) * nx + (piece.centre[1] - my) * ny > 0 ? -11 : 11) / scale;
  return [mx + nx * off, my + ny * off];
}

/** The letters of the bands, of the facings, of the casing of an elastic, of the collar, of the cuffs and of the flounce on the edges of the garment, once each. */
export function bandLabels(pattern: Pick<PatternView, 'bands' | 'bandEdges' | 'facings' | 'facingEdges' | 'collars' | 'collarEdges' | 'cuffs' | 'cuffEdges' | 'flounces' | 'flounceEdges' | 'elastics' | 'elasticEdges'> | null, paths: readonly PiecePath[], scale: number): SeamLabel[] {
  const out = new Map<string, SeamLabel>();
  const add = (kind: string, sides: readonly BandEdgeView[], labelOf: (index: number) => number | undefined) => {
    for (const side of sides) {
      const letter = labelOf(side.band);
      if (letter === undefined) continue;
      const key = `${kind}-${side.piece}-${side.edge}`;
      const gather = paths.find((p) => p.id === side.piece)?.edges[side.edge]?.gather;
      const label = edgeLabel(paths, side, scale, { key, label: letter, dart: false, diffMm: null, sewnMm: gather?.toMm });
      if (label !== null) out.set(key, label);
    }
  };
  add('band', pattern?.bandEdges ?? [], (i) => pattern?.bands?.[i]?.label);
  // The label of a facing, of a collar or of a cuff that does not hold says nothing.
  add('facing', pattern?.facingEdges ?? [], (i) => (pattern?.facings?.[i]?.problem === null ? pattern.facings[i].label : undefined));
  add('collar', pattern?.collarEdges ?? [], (i) => (pattern?.collars?.[i]?.problem === null ? pattern.collars[i].labels[0] : undefined));
  add('cuff', pattern?.cuffEdges ?? [], (i) => (pattern?.cuffs?.[i]?.problem === null ? pattern.cuffs[i].label : undefined));
  // In a hem there is no casing to sew, and no letter.
  add('elastic', pattern?.elasticEdges ?? [], (i) => (pattern?.elastics?.[i]?.problem === null && pattern.elastics[i].at === 'waist' ? pattern.elastics[i].label : undefined));
  add('flounce', pattern?.flounceEdges ?? [], (i) => pattern?.flounces?.[i]?.label);
  return [...out.values()];
}
