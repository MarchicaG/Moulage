import type { CurveKind, Event, HoverKind, InteractionView, LinesView, Mode, RefLineKey, SnapKey } from '../generated';
import { fmt } from '../i18n';
import { formatCm } from '../input/units';
import { strings } from '../strings';
import { refusalText } from './fileLogic';

/** What the contextual bar shows for the current selection; `null` when it must not be shown. */
export type BarState =
  | { type: 'curve'; kind: CurveKind; length: string; hem: HemText | null; inner: HemText | null }
  | { type: 'node' };

/** What the bar says of a lengthened hem (D98): "+50 cm" and "a ruota", and the sentence behind them. */
export interface HemText {
  short: string;
  title: string;
}

/**
 * The contextual bar follows the selection of the core (D24). The length is the core's
 * `lengthMm` of the curve: while it is not known (`0`, or the curve is `stale` after a change
 * of the body) the bar shows a dash, or an approximate value when there is one.
 */
export function barState(interaction: Pick<InteractionView, 'mode' | 'selection'> | null, lines: LinesView | null): BarState | null {
  if (interaction === null || interaction.mode !== 'lines' || interaction.selection === null) return null;
  const sel = interaction.selection;
  if (sel.type === 'node') return { type: 'node' };
  if (sel.type !== 'curve') return null;
  const curve = lines?.curves.find((c) => c.id === sel.id);
  return {
    type: 'curve',
    kind: sel.kind,
    length: lengthText(curve?.lengthMm ?? 0, curve?.stale ?? false),
    hem: hemText(curve?.dropMm ?? 0, curve?.fanDeg ?? null),
    inner: innerCutText(curve?.innerCutMm ?? null),
  };
}

/**
 * How much the garment goes on below the line, as the core says it (`dropMm`, `fanDeg` of the
 * line): "+50 cm · a ruota", or `null` when the hem is the line itself and does not open.
 */
export function hemText(dropMm: number, fanDeg: number | null): HemText | null {
  const drop = Number.isFinite(dropMm) && dropMm > 0;
  const fan = fanDeg !== null && fanDeg > 0;
  if (!drop && !fan) return null;
  const parts: string[] = [];
  const title: string[] = [];
  if (drop) {
    parts.push(strings.hemDrop.replace('{n}', fmt.cm(dropMm)));
    title.push(strings.hemDropTitle.replace('{n}', fmt.cm(dropMm)));
  }
  if (fan) {
    parts.push(strings.hemFan);
    title.push(strings.hemFanTitle);
  }
  return { short: parts.join(' · '), title: title.join(' ') };
}

/**
 * A line that goes on into a piece past the last line it meets and cuts it, as the core says
 * it (`innerCutMm`, D31): "pince di 3 cm" and the sentence behind it; `null` otherwise.
 */
export function innerCutText(innerCutMm: number | null): HemText | null {
  if (innerCutMm === null || !Number.isFinite(innerCutMm) || innerCutMm <= 0) return null;
  const n = fmt.cm(innerCutMm);
  return { short: strings.innerCut.replace('{n}', n), title: strings.innerCutTitle.replace('{n}', n) };
}

/** "—" when unknown, "circa 41,5 cm" while the path is being recomputed, "41,5 cm" otherwise. */
export function lengthText(lengthMm: number, stale: boolean): string {
  if (!Number.isFinite(lengthMm) || lengthMm <= 0) return strings.lengthUnknown;
  const cm = formatCm(lengthMm);
  return stale ? `${strings.approximately} ${cm}` : cm;
}

/** The name of what the pointer snaps to, for the chip; `null` when nothing. */
export function snapLabel(snap: SnapKey | null): string | null {
  if (snap === null) return null;
  switch (snap.type) {
    case 'node':
    case 'curve':
    case 'tight':
      return strings.snap[snap.type];
    case 'landmark':
      return strings.snap.landmark[snap.key];
    case 'refLine':
      return strings.snap.refLine[snap.key];
  }
}

/**
 * The CSS cursor of the canvas: a tool in Linee, a hand on the garment worn in Corpo. During a
 * gesture `hover` is what the gesture started on (the core keeps it), so a node being moved
 * shows a closed hand. A line shows the hand only where a drag moves it (`moves`): elsewhere a
 * tap selects it and a drag draws.
 */
export function cursorFor(mode: Mode, hover: HoverKind, { gestureActive = false, pullingCloth = false, moves = false } = {}): string {
  if (mode === 'body') return pullingCloth ? 'grabbing' : hover === 'cloth' ? 'grab' : '';
  if (mode === 'pieces') return hover === 'region' || hover === 'piece' ? 'pointer' : '';
  // Beside the table the lines are moved and bent, not drawn: the body itself orbits.
  if (mode === 'pattern' && hover === 'body') return '';
  if (mode !== 'lines' && mode !== 'pattern') return '';
  switch (hover) {
    case 'slider':
      return gestureActive ? 'grabbing' : 'grab';
    case 'node':
    case 'curve':
      if (moves) return gestureActive ? 'grabbing' : 'grab';
      return gestureActive ? 'crosshair' : 'pointer';
    case 'body':
      return 'crosshair';
    case 'background':
    case 'none':
    // Regions and pieces are hovered in the Pezzi mode only (handled above).
    case 'region':
    case 'piece':
    // The garment is hovered in the Corpo mode only.
    case 'cloth':
      return '';
  }
}

/** The hint when the document has no line yet. */
export function showHint(mode: Mode, lines: LinesView | null): boolean {
  return mode === 'lines' && lines !== null && lines.curves.length === 0;
}

/** How a line is moved: said while there are lines and none is selected, until one was moved. */
export function showMoveHint(interaction: Pick<InteractionView, 'mode' | 'selection'> | null, lines: LinesView | null, moved: boolean): boolean {
  return !moved && interaction?.mode === 'lines' && interaction.selection === null && (lines?.curves.length ?? 0) > 0;
}

/** The text of a toast for an event of the core; `null` for one that is not a toast (`exportReady`). */
export function toastText(e: Event): string | null {
  switch (e.type) {
    case 'commandRejected':
      // The print bar says why in its own words (and which piece), and stays on screen.
      if (e.reason === 'notPrintable' && e.print !== undefined) return null;
      if (e.reason === 'invalidDocument' && e.document !== undefined) return refusalText(e.document);
      return strings.rejectReason[e.reason];
    case 'historyRepaired':
      return strings.historyRepaired;
    case 'exportReady':
    case 'documentReady':
    // Said once, and then no more (`hemsNoticeDue`).
    case 'hemsWidened':
      return null;
  }
}

export interface Toast {
  id: number;
  text: string;
  /** A notice of the UI (neutral), not a refusal of the core. */
  notice?: boolean;
  /** A button of the notice ("Annulla"): the toast stays longer so it can be reached. */
  action?: ToastAction;
}

export interface ToastAction {
  label: string;
  run: () => void;
}

export const TOAST_ACTION_MS = 8000;

export const TOAST_MS = 3500;
export const TOAST_MAX = 3;
/** Time to read one character: a sentence that says what to do is longer than `TOAST_MS` allows. */
const READ_MS = 55;

/** How long a toast stays: as long as it takes to read it, never under the time of its kind nor over 10 s. */
export function toastMs(text: string, action: boolean): number {
  return Math.max(action ? TOAST_ACTION_MS : TOAST_MS, Math.min(10_000, text.length * READ_MS));
}

/** Adds a toast: the same text twice becomes one (and restarts), the oldest go beyond `TOAST_MAX`. */
export function pushToast(list: readonly Toast[], id: number, text: string, notice = false, action?: ToastAction): Toast[] {
  const base: Toast = notice ? { id, text, notice } : { id, text };
  const toast: Toast = action === undefined ? base : { ...base, action };
  return [...list.filter((t) => t.text !== text), toast].slice(-TOAST_MAX);
}

/** Whether the pointer rests on the chip; a click unmounts the chip without a `pointerleave`, so forgetting it clears this too. */
export class ChipHold {
  held = false;
  forget(): void {
    this.held = false;
  }
}

/** What changes in the lines when a gesture traces: the curves and their lengths. */
export function linesSignature(lines: LinesView | null): string {
  return lines === null ? '' : lines.curves.map((c) => `${c.id}:${c.lengthMm}`).join(',');
}

/** How long the chip "Ricalca" stays after the pointer left the reference, so a mouse can reach it. */
export const TRACE_GRACE_MS = 4000;

/**
 * The reference the chip "Ricalca" offers. A mouse or a pen in range: `referenceUnderPointer`. A finger has
 * no hover: the core names the reference in `snap` while it touches, and the chip keeps it after the lift.
 * Only the reference as the core named it: `remembered` is that name, nothing computed here.
 */
export function traceOffer(interaction: InteractionView | null, remembered: RefLineKey | null): RefLineKey | null {
  if (interaction === null || interaction.mode !== 'lines') return null;
  const key = interaction.referenceUnderPointer ?? remembered;
  return key !== null && strings.trace[key] !== undefined ? key : null;
}

/** The reference to remember after this state: what the core names now, kept after a lift of the finger. */
export function rememberReference(interaction: InteractionView | null, before: RefLineKey | null): RefLineKey | null {
  if (interaction === null || interaction.mode !== 'lines') return null;
  if (interaction.referenceUnderPointer !== null) return interaction.referenceUnderPointer;
  if (interaction.snap?.type === 'refLine') return interaction.snap.key;
  // A new press away from any reference forgets it; a pointer that merely left keeps it for the grace time.
  if (interaction.gestureActive) return null;
  return before;
}
