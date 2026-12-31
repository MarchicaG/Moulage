import { CENTRE_BACK } from '../generated';
import type { ClosureEdgeView, ClosureView, FabricView, GuideView, PatternView, PieceView, PrintMissing, FlounceView, SewingStepView, SizeCheck, SizesView } from '../generated';
import { fmt } from '../i18n';
import type { Stretch } from '../i18n/it/ready';
import { strings } from '../strings';
import { letterOf, refusalSentence } from './patternLogic';
import { pieceLabel } from './piecesLogic';
import { refusalText, warningLines } from './printLogic';
import { flounceStep } from './flounceLogic';
import { slitStep } from './slitLogic';
import { flyStep, zipStep } from './zipLogic';

export interface ReadyTarget {
  piece: number;
  /** The curve of an edge to select; the piece alone when absent. */
  curve?: number;
}

export interface ReadyState {
  tone: 'ok' | 'warn' | 'wait';
  text: string;
  target: ReadyTarget | null;
}

/** "Name – sentence": the piece first, so that it reads after "Manca:". */
function named(pieces: readonly PieceView[], piece: number, sentence: string): string {
  return `${pieceLabel(pieces, piece)} – ${sentence}`;
}

/** What is missing, in a sentence: one for each reason the core gives (`guide.missing`). */
export function missingText(missing: PrintMissing, pieces: readonly PieceView[]): string {
  const why = missing.why;
  switch (why.type) {
    case 'notShown':
    case 'preparing':
      return strings.ready.why[why.type];
    case 'blocked': {
      const b = why.why;
      if (b.type === 'noPieces') return strings.ready.why.noPieces;
      // A hem or an opening refused: the sentence of the table, with its reason (`selfSeam`…).
      if (b.type === 'hemRefused') return named(pieces, b.piece, refusalSentence({ type: 'hemCrossing', curve: b.curve, piece: b.piece }, false, b.piece, pieces));
      if (b.type === 'spreadRefused') return named(pieces, b.piece, refusalSentence(b, false, b.piece, pieces));
      return refusalText(b, pieces);
    }
    case 'warning':
      return warningLines([why.warning], pieces)[0]!.text;
  }
}

/**
 * The line over the table: "Pronto per la stampa" when the core says the pattern prints
 * (`guide.printable`); else the first thing in the way as the core names it (`guide.missing`),
 * with the piece or the edge it names to select. Nothing is worked out here.
 */
export function readyState(
  pieces: readonly PieceView[],
  guide: Pick<GuideView, 'printable' | 'missing'> | null,
): ReadyState {
  if (guide?.printable === true) return { tone: 'ok', text: strings.ready.ready, target: null };
  const missing = guide?.missing ?? null;
  if (missing === null) return { tone: 'wait', text: strings.ready.why.preparing, target: null };
  const wait = missing.why.type === 'notShown' || missing.why.type === 'preparing';
  const what = missingText(missing, pieces);
  const target: ReadyTarget | null = missing.piece === null ? null : missing.curve === null ? { piece: missing.piece } : { piece: missing.piece, curve: missing.curve };
  return { tone: wait ? 'wait' : 'warn', text: wait ? what : strings.ready.missing(what), target };
}

/**
 * Length in metres, rounded up to the 10 cm as the PDF cover does (a hair of 1e-6 mm is not a step), "1.3"; a whole
 * metre is said as the cover says it, "1" (N5 of the review M5-2).
 */
export function fabricMetres(lengthMm: number): string {
  const dm = Math.max(1, Math.ceil((lengthMm - 1e-6) / 100));
  return dm % 10 === 0 ? String(dm / 10) : fmt.num(dm / 10, 1);
}

const widthCm = (mm: number): string => String(Math.round(mm / 10));

/** The sentence of the fabric to buy, and the piece to select when one does not fit; `null` without a fabric. */
export function fabricLine(fabric: FabricView | null, pieces: readonly PieceView[]): { text: string; piece: number | null } | null {
  if (fabric === null) return null;
  if (fabric.type === 'need') return { text: strings.ready.fabric(fabricMetres(fabric.lengthMm), widthCm(fabric.widthMm)), piece: null };
  return { text: strings.ready.tooWide(pieceLabel(pieces, fabric.piece), widthCm(fabric.widthMm)), piece: fabric.piece };
}

/** How a step with an opening (D116) is said: the first one of the list says the opening, the others only their seam. */
export interface OpeningContext {
  /** This is the first step of the list with an opening. */
  first: boolean;
  /** It is the only step with an opening. */
  alone: boolean;
  /** Some step of the opening has the mark: the zip goes there. */
  marked: boolean;
  /** The opening with the mark, for the step of the zip that has no closure of its own. */
  found?: SewingStepView['opening'];
}

/** Whole centimetres, at least one, as on the cover: the core measures, the mark says the exact place. */
const cmOf = (mm: number): string => String(Math.max(1, Math.round(mm / 10)));

/** The longest zip for an opening, whole centimetres: the one the cover says to buy (`zip::found` of `mou-io`). */
const zipCm = (mm: number): number => Math.max(1, Math.floor((mm + 0.01) / 10));

/**
 * The stretches of the seams of a step that stay open, for a slit or a zip (`edges` with an open part): which seams,
 * when the step has more than one, and which side. `null` without any.
 */
function openStretch(step: SewingStepView, closures: readonly Pick<ClosureView, 'place'>[] = [], edges: readonly ClosureEdgeView[] = []): Stretch | null {
  const open = edges.filter((e) => e.openMm !== null && e.label >= step.label && e.label < step.label + step.count);
  if (open.length === 0) return null;
  const labels = [...new Set(open.map((e) => e.label))].sort((a, b) => a - b);
  const place = closures[open[0]!.closure]?.place;
  return { letters: step.count > 1 ? labels.map(letterOf) : [], side: place === 'left' || place === 'right' ? place : null };
}

/**
 * The sentence of one step, with the letters of the table: "Chiudi le pince A e B", "Cuci C con C e D con D".
 * `opening`: where the step stands in the opening of the garment (D116), as `sewingList` reads it from the list.
 */
export function sewingStepText(
  step: SewingStepView,
  opening: OpeningContext = { first: true, alone: true, marked: true },
  closures: PatternView['closures'] = [],
  slits: PatternView['slits'] = [],
  slitEdges: PatternView['slitEdges'] = [],
  backLaps: ReadonlySet<number> = new Set(),
  closureEdges: PatternView['closureEdges'] = [],
  flounce?: FlounceView,
  elastics: PatternView['elastics'] = [],
): string {
  const { step: say, opening: centre, overZip, overSlit } = strings.ready;
  if (step.kind === 'hem') return say.hem;
  if (step.kind === 'lap') return say.lap(backLaps.has(step.label) ? 'back' : 'front');
  if (step.kind === 'overlap') return say.overlap(step.place === undefined ? null : step.place === 'centreFront' ? 'front' : 'back');
  if (step.kind === 'buttons') return say.buttons;
  if (step.kind === 'waistStrip') return say.waistStrip;
  if (step.kind === 'openEdges') return say.openEdges(step.place === 'centreFront' ? 'front' : 'back');
  if (step.kind === 'bias') return say.bias(step.bias ?? { neckline: true, top: false, armholes: 0 });
  if (step.kind === 'slit') return slitStep(step.closure === undefined ? undefined : slits[step.closure]);
  if (step.kind === 'fly') return flyStep(step.closure === undefined ? undefined : closures[step.closure]);
  if (step.kind === 'zip') {
    // The zip of no closure is the one of the centre the core opens by itself: its length and place are those of the opening.
    const own = step.closure === undefined ? undefined : closures[step.closure];
    const found = step.closure === undefined ? opening.found : undefined;
    return zipStep(own ?? (found === undefined ? undefined : { labelCm: zipCm(found.totalMm), place: found.back ? 'centreBack' : 'centreFront' }));
  }
  if (step.kind === 'elastic') {
    const at = step.elastic === undefined ? undefined : elastics[step.elastic]?.at;
    return at === 'sleeve' || at === 'leg' ? say.elasticHem(at) : say.elastic(Array.from({ length: step.count }, (_, i) => letterOf(step.label + i)));
  }
  if (step.kind === 'flounce') return flounceStep(flounce, [letterOf(step.label)]);
  const letters = Array.from({ length: step.count }, (_, i) => letterOf(step.label + i));
  if (step.kind === 'pocket' || step.kind === 'dart' || step.kind === 'band' || step.kind === 'facing' || step.kind === 'collar' || step.kind === 'cuff') return say[step.kind](letters);
  // Neither the stretch of a zip nor that of a slit is sewn.
  const zip = openStretch(step, closures, closureEdges);
  const slit = openStretch(step, slits, slitEdges);
  const over = `${zip === null ? '' : overZip(zip)}${slit === null ? '' : overSlit(slit)}`;
  if (step.kind !== 'close') return `${say[step.kind](letters)}${over}`;
  const o = step.opening;
  if (o === undefined) return `${say.close(letters)}${over}`;
  const start = slit === null ? 'bottom' : 'slit';
  const at = o.back ? 'back' : 'front';
  if (opening.alone) return o.whole ? centre.whole(letters, at) : centre.marked(letters, at, start, cmOf(o.openMm));
  const what = o.whole ? centre.skip(letters) : centre.sew(letters, start, cmOf(o.openMm));
  if (opening.first) return `${centre.head(at, opening.marked ? cmOf(o.totalMm) : null)} ${what}`;
  return `${what}${o.whole ? centre.skipPart : centre.sewPart}`;
}

/** The letters of the facings of the laps on the centre back (`SewingStepView.label` of their step). */
export function backLapLabels(pattern: Pick<PatternView, 'pieces' | 'laps'> | null): Set<number> {
  const centre = (lap: NonNullable<PatternView['laps']>[number]) => pattern?.pieces.find((p) => p.id === lap.piece)?.edges[lap.edge]?.centre;
  return new Set((pattern?.laps ?? []).filter((l) => centre(l) === CENTRE_BACK).map((l) => l.label));
}

/** The steps as the list the user opens, in the order of the core; `closures` and `slits` give the zips and the slits their length, `slitEdges` say which seams start at a slit, `flounce` how it is sewn, `elastics` where each is. */
export function sewingList(sewing: readonly SewingStepView[], closures: PatternView['closures'] = [], slits: PatternView['slits'] = [], slitEdges: PatternView['slitEdges'] = [], backLaps?: ReadonlySet<number>, closureEdges?: PatternView['closureEdges'], flounce?: FlounceView, elastics?: PatternView['elastics']): string[] {
  const open = sewing.filter((s) => s.opening !== undefined);
  const alone = open.length <= 1;
  const marked = open.some((s) => s.opening?.whole === false);
  // A centre that is all open takes "the closure": a length only where a zip stops at a mark.
  const found = marked ? open[0]?.opening : undefined;
  return sewing.map((s) => sewingStepText(s, { first: s === open[0], alone, marked, found }, closures, slits, slitEdges, backLaps, closureEdges, flounce, elastics));
}

export type SizeMark = 'ok' | 'warn' | 'blocked' | 'wait' | 'none';

/** What to show on the chip of `size`: the state the core found, "wait" while it still has to come, nothing otherwise. */
export function sizeMark(sizes: Pick<SizesView, 'running' | 'checks'> | null, size: number): SizeMark {
  const c = sizes?.checks.find((k) => k.size === size);
  if (c !== undefined) return c.state;
  return sizes?.running === true ? 'wait' : 'none';
}

/** The size checks worth showing: none while there is no piece (an empty document has nothing to hold or not hold). */
export function sizesWorthShowing<T>(sizes: T | null, pieceCount: number): T | null {
  return pieceCount === 0 ? null : sizes;
}

/** The sentence a screen reader says for a chip; `''` when there is nothing to say. */
export function sizeSentence(sizes: Pick<SizesView, 'running' | 'checks'> | null, size: number): string {
  const c: SizeCheck | undefined = sizes?.checks.find((k) => k.size === size);
  const mark = sizeMark(sizes, size);
  const say = strings.ready.size;
  if (mark === 'wait') return say.wait(size);
  const kind = c === undefined ? null : sizeKind(c);
  return kind === null ? '' : say[kind](size);
}

function sizeKind(c: SizeCheck): 'blocked' | 'seam' | 'warn' | 'zip' | null {
  if (c.state === 'ok') return c.closureShort === true ? 'zip' : null;
  if (c.state === 'blocked') return 'blocked';
  // The core says which warning it is (m9 of the review M5-1): no threshold here.
  return c.seamOff ? 'seam' : 'warn';
}

/** The line under the chips: the first size that does not hold, then how many more; `''` when all hold. */
export function sizesSummary(sizes: Pick<SizesView, 'checks'> | null): string {
  const checks = sizes?.checks ?? [];
  const bad = checks.filter((c) => c.state !== 'ok');
  // Nothing to repair: said only when every size holds.
  const shown = bad.length === 0 ? checks.filter((c) => c.closureShort === true) : bad;
  const kind = shown.length === 0 ? null : sizeKind(shown[0]!);
  // Said once, not as a list of all the sizes there are.
  if (kind !== null && shown.length > 2 && shown.length === checks.length && shown.every((c) => sizeKind(c) === kind)) return strings.ready.everySize[kind];
  return summaryOf(shown);
}

function summaryOf(bad: readonly SizeCheck[]): string {
  if (bad.length === 0) return '';
  const first = sizeSentence({ running: false, checks: [bad[0]!] }, bad[0]!.size);
  const text = first.charAt(0).toUpperCase() + first.slice(1);
  return strings.ready.sizesSummary(text, bad.slice(1).map((c) => c.size));
}

