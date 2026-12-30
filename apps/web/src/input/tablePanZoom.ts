/**
 * Pan and zoom of the pattern table: pure functions plus a small pointer controller. The view
 * maps table millimetres to screen pixels: `px = mm * scale + (x, y)`, or, `turned` a quarter with the
 * top to the left, `(y mm, -x mm) * scale + (x, y)`. No geometry of the garment lives here, only the
 * camera of a flat sheet.
 */

import type { TableHit } from './tablePointer';

export interface TableView {
  /** Pixels per mm. */
  scale: number;
  /** Screen position of the table origin, px. */
  x: number;
  y: number;
  /** The table lies on its side, its top to the left. */
  turned?: boolean;
}

/** From 1 px per 10 mm (a whole skirt on a phone) to 8 px per mm (a seam allowance). */
export const MIN_SCALE = 0.04; // two A0 sheets on the table of a phone need less than 0.1
export const MAX_SCALE = 8;
const FIT_MARGIN_PX = 24;

const clampScale = (s: number): number => Math.min(MAX_SCALE, Math.max(MIN_SCALE, s));

/**
 * The view that shows the whole table, centred, with a margin. `insets` are bands of the panel,
 * px, covered by its own controls (the status line on top, the ruler and "Inquadra" below): the
 * table is fitted between them. `right` is room for a handle that stands out of the table there.
 */
export function fitView(
  tableMm: readonly [number, number],
  widthPx: number,
  heightPx: number,
  insets: { top: number; bottom: number; right?: number } = { top: 0, bottom: 0 },
): TableView {
  const [w, h] = tableMm;
  const top = Math.max(0, insets.top);
  // The insets give way on a panel too small for them: the table never gets less than half of it.
  const width = widthPx - Math.min(Math.max(0, insets.right ?? 0), widthPx / 4);
  const band = Math.max(heightPx - top - Math.max(0, insets.bottom), heightPx / 2);
  const y0 = Math.min(top, heightPx - band);
  if (!(w > 0 && h > 0 && widthPx > 0 && band > 0)) return { scale: 1, x: 0, y: 0 };
  const margin = Math.min(FIT_MARGIN_PX, widthPx / 8, band / 8);
  const scale = clampScale(Math.min((width - 2 * margin) / w, (band - 2 * margin) / h));
  return { scale, x: (width - w * scale) / 2, y: y0 + (band - h * scale) / 2 };
}

/** Lying on its side the table must come out this much larger to be shown so. */
const TURN_GAIN = 1.25;

/**
 * `fitView` for the sheets of a print, only looked at: a column of many rows, thin as a thread in a panel
 * that is low and wide, lies on its side, where it has the length of the panel.
 */
export function fitSheets(sizeMm: readonly [number, number], widthPx: number, heightPx: number, insets: { top: number; bottom: number }): TableView {
  const upright = fitView(sizeMm, widthPx, heightPx, insets);
  const lying = fitView([sizeMm[1], sizeMm[0]], widthPx, heightPx, insets);
  if (lying.scale < upright.scale * TURN_GAIN) return upright;
  return { ...lying, y: lying.y + sizeMm[0] * lying.scale, turned: true };
}

/** The view as the transform of the group that holds the table. */
export function viewTransform(view: TableView): string {
  return `translate(${view.x} ${view.y})${view.turned === true ? ' rotate(-90)' : ''} scale(${view.scale})`;
}

/**
 * The view that keeps a piece where it is on screen when the table lays the pieces out again: with a
 * collar the pieces change rows, and the one looked at from near would go out of sight.
 */
export function followPiece(view: TableView, before: readonly [number, number], after: readonly [number, number]): TableView {
  return panBy(view, (before[0] - after[0]) * view.scale, (before[1] - after[1]) * view.scale);
}

export function panBy(view: TableView, dxPx: number, dyPx: number): TableView {
  return { ...view, x: view.x + dxPx, y: view.y + dyPx };
}

/** Multiplies the scale by `factor` (within the limits), keeping the table point under (`px`, `py`) fixed. */
export function zoomAt(view: TableView, factor: number, px: number, py: number): TableView {
  const scale = clampScale(view.scale * factor);
  const k = scale / view.scale;
  return { ...view, scale, x: px - (px - view.x) * k, y: py - (py - view.y) * k };
}

/** Zoom factor of one wheel event: smooth for a mouse wheel, finer for a trackpad. `deltaMode` is the DOM one. */
export function wheelFactor(deltaY: number, deltaMode = 0): number {
  const px = deltaMode === 1 ? deltaY * 16 : deltaMode === 2 ? deltaY * 400 : deltaY;
  return Math.exp(-Math.max(-200, Math.min(200, px)) * 0.0015);
}

export interface Ruler {
  mm: number;
  /** Length of the tick on screen, px. */
  px: number;
  label: string;
}

const RULER_STEPS_MM = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000];

/** A round length (1, 2, 5, 10 cm ...) whose tick is between 50 and 150 px at this scale. */
export function rulerFor(scale: number): Ruler {
  let mm = RULER_STEPS_MM[RULER_STEPS_MM.length - 1] ?? 1000;
  for (const step of RULER_STEPS_MM) {
    if (step * scale >= 50) {
      mm = step;
      break;
    }
  }
  const label = mm >= 10 ? `${mm / 10} cm` : `${mm} mm`;
  return { mm, px: mm * scale, label };
}

/** Where a point of the table lies on screen. */
export const toScreen = (view: TableView, xMm: number, yMm: number): [number, number] =>
  view.turned === true ? [yMm * view.scale + view.x, view.y - xMm * view.scale] : [xMm * view.scale + view.x, yMm * view.scale + view.y];

/** A pointer movement under this many pixels is a tap, not a pan. */
export const TAP_SLOP_PX = 6;

/** The gesture on an edge, as the controller needs it (implemented by `EdgeGesture`). */
export interface EdgeDriver {
  /** Begins a drag of the edge under the press; `false` if it cannot (a gesture is open): the press then pans. */
  start(hit: TableHit, p: { x: number; y: number }): boolean;
  move(p: { x: number; y: number }): void;
  end(p: { x: number; y: number }): void;
  /** The gesture turned into a pan: revert it. */
  cancel(): void;
}

export interface TableGestureHost {
  /** The current view (read at every event: the host owns it). */
  getView(): TableView;
  /** The view changed because the user moved it. */
  setView(view: TableView): void;
  /** A tap on what was under the finger at press time (a piece, an edge, the bare table), at `p` px. */
  tap(hit: TableHit, p: { x: number; y: number }): void;
  /** What is under the pointer at press time; `client` is the point of the window. */
  hitAt(target: EventTarget | null, client: { x: number; y: number }): TableHit;
  /** Drags of margins and the hem; without it the table only pans. */
  edge?: EdgeDriver;
}

interface Tracked {
  x: number;
  y: number;
}

/**
 * Pointer input of the table: one pointer pans (a short press is a tap), two pointers pan and
 * pinch together, the wheel zooms towards the cursor. Attach to the SVG element.
 */
export class TablePointerController {
  private pointers = new Map<number, Tracked>();
  private downAt: { x: number; y: number; hit: TableHit } | null = null;
  private moved = false;
  /** A one-pointer drag of an edge is in progress: the pointer does not pan. */
  private grabbed = false;

  constructor(private readonly host: TableGestureHost) {}

  attach(el: Element): () => void {
    const down = (e: Event) => this.down(el, e as PointerEvent);
    const move = (e: Event) => this.move(el, e as PointerEvent);
    const up = (e: Event) => this.up(el, e as PointerEvent, false);
    const cancel = (e: Event) => this.up(el, e as PointerEvent, true);
    const wheel = (e: Event) => this.wheel(el, e as WheelEvent);
    el.addEventListener('pointerdown', down);
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
    el.addEventListener('pointercancel', cancel);
    el.addEventListener('wheel', wheel, { passive: false });
    return () => {
      el.removeEventListener('pointerdown', down);
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerup', up);
      el.removeEventListener('pointercancel', cancel);
      el.removeEventListener('wheel', wheel);
      this.pointers.clear();
    };
  }

  private local(el: Element, e: { clientX: number; clientY: number }): Tracked {
    const r = el.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }

  down(el: Element, e: PointerEvent): void {
    const p = this.local(el, e);
    if (this.pointers.size === 0) {
      const hit = this.host.hitAt(e.target, { x: e.clientX, y: e.clientY });
      this.downAt = { ...p, hit };
      this.moved = false;
      this.grabbed = hit.grab && (this.host.edge?.start(hit, p) ?? false);
    } else {
      this.moved = true; // a second finger: never a tap
      if (this.grabbed) {
        this.host.edge?.cancel(); // the gesture on the edge became a pan
        this.grabbed = false;
      }
    }
    this.pointers.set(e.pointerId, p);
    el.setPointerCapture?.(e.pointerId);
  }

  move(el: Element, e: PointerEvent): void {
    const prev = this.pointers.get(e.pointerId);
    if (prev === undefined) return;
    const p = this.local(el, e);
    if (this.grabbed) {
      this.host.edge?.move(p);
    } else if (this.pointers.size === 1) {
      if (!this.moved && this.downAt !== null && Math.hypot(p.x - this.downAt.x, p.y - this.downAt.y) < TAP_SLOP_PX) return;
      this.moved = true;
      this.host.setView(panBy(this.host.getView(), p.x - prev.x, p.y - prev.y));
    } else if (this.pointers.size === 2) {
      const other = [...this.pointers.entries()].find(([id]) => id !== e.pointerId)?.[1];
      if (other === undefined) return;
      const before = Math.hypot(prev.x - other.x, prev.y - other.y);
      const after = Math.hypot(p.x - other.x, p.y - other.y);
      const midBefore = { x: (prev.x + other.x) / 2, y: (prev.y + other.y) / 2 };
      const midAfter = { x: (p.x + other.x) / 2, y: (p.y + other.y) / 2 };
      let view = panBy(this.host.getView(), midAfter.x - midBefore.x, midAfter.y - midBefore.y);
      if (before > 1 && after > 1) view = zoomAt(view, after / before, midAfter.x, midAfter.y);
      this.host.setView(view);
    }
    this.pointers.set(e.pointerId, p);
  }

  up(el: Element, e: PointerEvent, cancelled: boolean): void {
    if (!this.pointers.delete(e.pointerId)) return;
    el.releasePointerCapture?.(e.pointerId);
    if (this.grabbed) {
      this.grabbed = false;
      if (cancelled) this.host.edge?.cancel();
      else this.host.edge?.end(this.local(el, e));
    } else if (this.pointers.size === 0 && !cancelled && !this.moved && this.downAt !== null) {
      this.host.tap(this.downAt.hit, this.local(el, e));
    }
    if (this.pointers.size === 0) this.downAt = null;
  }

  wheel(el: Element, e: WheelEvent): void {
    e.preventDefault();
    const p = this.local(el, e);
    this.host.setView(zoomAt(this.host.getView(), wheelFactor(e.deltaY, e.deltaMode), p.x, p.y));
  }
}

/** What the white paper takes beyond the table, on screen: the widest light of a selected edge (half of its 22 px band) and a little. */
const PAPER_PAD_PX = 14;

/** The white rectangle under the table: the table of the core, and round it room for the light of an edge on its border. */
export function paperRect([w, h]: readonly [number, number], scale: number): { x: number; y: number; width: number; height: number; rx: number } {
  const pad = PAPER_PAD_PX / scale;
  return { x: -pad, y: -pad, width: w + 2 * pad, height: h + 2 * pad, rx: 6 / scale };
}
