/**
 * What the table tells the core about a pointer (D40, D41). The UI recognises *what* was touched
 * (every element of a piece carries its piece and line in `data-` attributes) and sends the point
 * in table millimetres; the core computes the values: the margin follows the finger in steps of
 * 1 mm, the hem in steps of 5 mm, and a drag is one step of Annulla. No geometry of the garment
 * lives here.
 */
import type { CoreClient } from '../core/client';
import type { PatternPieceView, PatternTarget } from '../generated';
import { clientGestureLocked } from '../ui/gestureLock';
import { strings } from '../strings';
import { spreadParts, spreadRefusedOn } from '../ui/patternLogic';

/** What is under a pointer on the table, and whether pressing it starts a drag of the edge. */
export interface TableHit {
  target: PatternTarget;
  /** A margin band or the hem: a press there drags it instead of panning the table. */
  grab: boolean;
  /** One of the two handles of the flounce: they change it by its command, not by the pointer of the table. */
  flounce?: 'depth' | 'waves';
}

export const NO_HIT: TableHit = { target: { type: 'none' }, grab: false };

interface Tagged {
  closest?(selector: string): { getAttribute(name: string): string | null } | null;
}

/** The hit of an element: the nearest `[data-hit]` (margin band, edge line), else the piece, else the bare table. */
export function hitOf(el: EventTarget | null): TableHit {
  const tagged = el as Tagged | null;
  const part = tagged?.closest?.('[data-hit]') ?? null;
  const flounce = part?.getAttribute('data-flounce');
  if (flounce === 'depth' || flounce === 'waves') return { target: { type: 'none' }, grab: true, flounce };
  const piece = Number(part?.getAttribute('data-piece-id') ?? tagged?.closest?.('[data-piece-id]')?.getAttribute('data-piece-id') ?? NaN);
  if (!Number.isInteger(piece) || piece < 0) return NO_HIT;
  const curve = Number(part?.getAttribute('data-curve') ?? NaN);
  const kind = part?.getAttribute('data-hit');
  if (part !== null && Number.isInteger(curve) && curve >= 0) {
    if (kind === 'margin') return { target: { type: 'margin', piece, curve }, grab: true };
    const end = part.getAttribute('data-end');
    if (kind === 'spread' && (end === 'first' || end === 'last')) return { target: { type: 'spread', edge: { piece, curve }, end }, grab: true };
    if (kind === 'zip') return { target: { type: 'closure', piece, curve }, grab: true };
    if (kind === 'slit') return { target: { type: 'slit', piece, curve }, grab: true };
    if (kind === 'edge') return { target: { type: 'edge', piece, curve }, grab: part.getAttribute('data-grab') === 'true' };
  }
  return { target: { type: 'piece', piece }, grab: false };
}

/** The handles that can lie over one another on the same seam: the end of a zip and that of a slit. */
const NEAR_HANDLES = '[data-hit="zip"], [data-hit="slit"]';

/**
 * What is under a press at `p` (px of the window), whose topmost element is `el`: where the handle of a zip and that
 * of a slit overlap, the one whose middle is nearer, not the one drawn last. `under` lists what is there.
 */
export function pressedAt(el: EventTarget | null, p: { x: number; y: number }, under: (x: number, y: number) => readonly Element[]): EventTarget | null {
  if (((el as Element | null)?.closest?.(NEAR_HANDLES) ?? null) === null) return el;
  let best: { el: Element; far: number } | null = null;
  for (const u of under(p.x, p.y)) {
    const handle = u.closest(NEAR_HANDLES);
    if (handle === null) continue;
    const r = handle.getBoundingClientRect();
    const far = Math.hypot(r.left + r.width / 2 - p.x, r.top + r.height / 2 - p.y);
    if (best === null || far < best.far) best = { el: handle, far };
  }
  return best?.el ?? el;
}

/** The point of the screen (px, relative to the table panel) as millimetres of the table. */
export function toMm(view: { scale: number; x: number; y: number; turned?: boolean }, p: { x: number; y: number }): [number, number] {
  if (view.turned === true) return [(view.y - p.y) / view.scale, (p.x - view.x) / view.scale];
  return [(p.x - view.x) / view.scale, (p.y - view.y) / view.scale];
}

/** A drag in progress, for the number beside the finger. */
export interface DragInfo {
  kind: 'margin' | 'hem' | 'spread' | 'zip' | 'slit';
  piece: number;
  curve: number;
  /** Where the finger is, px relative to the panel. */
  x: number;
  y: number;
  /** The drop of the line when the hem was grabbed, mm; `null` for a margin. */
  fromMm?: number | null;
}

/** The drop of the hem `drag` is on, as the table has it now; `null` for a margin or an edge that is gone. */
function dropOf(pieces: readonly PatternPieceView[], drag: Pick<DragInfo, 'kind' | 'piece' | 'curve'>): number | null {
  if (drag.kind !== 'hem') return null;
  return pieces.find((p) => p.id === drag.piece)?.edges.find((e) => e.curve === drag.curve)?.dropMm ?? null;
}

/**
 * The hem being dragged up out of a drop that does not fit (M2 review 2, n3): its line and its drop
 * now, while the drop is shorter than at the grab and a piece still refuses the line. `null`
 * otherwise (going down the core stops the drag at the last drop that fits).
 */
export function shorterHem(pieces: readonly PatternPieceView[], drag: DragInfo | null): { curve: number; mm: number } | null {
  if (drag === null || drag.kind !== 'hem' || drag.fromMm == null) return null;
  const mm = dropOf(pieces, drag);
  if (mm === null || mm >= drag.fromMm) return null;
  const refused = pieces.some((p) => p.refused?.type === 'hemCrossing' && p.refused.curve === drag.curve);
  return refused ? { curve: drag.curve, mm } : null;
}

/**
 * "12 mm" while the margin is dragged, "orlo +40 mm" for the hem ("orlo +650 mm · non entra ancora"
 * while a hem that does not fit is dragged up), "si apre di 14 cm (×1,6)" for the opening (nothing
 * at ×1; "×4,2 · non entra" while it is refused); `''` if the edge is not on the table.
 */
export function dragText(pieces: readonly PatternPieceView[], drag: Pick<DragInfo, 'kind' | 'piece' | 'curve' | 'fromMm'>): string {
  const edges = pieces.find((p) => p.id === drag.piece)?.edges.filter((e) => e.curve === drag.curve);
  if (edges === undefined || edges.length === 0) return '';
  if (drag.kind === 'hem') {
    return strings.table.hemDragged(Math.round(edges[0]?.dropMm ?? 0), shorterHem(pieces, { x: 0, y: 0, ...drag }) !== null);
  }
  if (drag.kind === 'zip' || drag.kind === 'slit') return ''; // the core says the length of the zip or the slit selected
  if (drag.kind === 'spread') return spreadParts(edges, edges.some((e) => e.hem), spreadRefusedOn(pieces, drag.curve)).join(' · ');
  const e = edges.find((q) => q.kind !== 'dart') ?? edges[0];
  return `${Math.round(e?.allowanceMm ?? 0)} mm`;
}

/** The end of a zip or of a slit. */
const isOpening = (t: PatternTarget): t is Extract<PatternTarget, { type: 'closure' | 'slit' }> => t.type === 'closure' || t.type === 'slit';

type Host = Pick<CoreClient, 'dispatch' | 'getState' | 'beginGesture' | 'beforeFrame'>;

/** Two taps on the same handle this close in time (ms) are a double tap. */
export const DOUBLE_TAP_MS = 450;

/**
 * The pointer gesture on an edge of a piece. `start` sends `patternPointer down` (the core selects
 * the edge and, on a margin or the hem, begins to edit); the moves are coalesced into the next
 * animation frame; `end` sends `up`, `cancel` reverts the edits (a gesture that turns into a pan).
 */
export class EdgeGesture {
  private open: { gesture: number; hit: TableHit; fromMm: number | null; from: { x: number; y: number }; moved: boolean } | null = null;
  /** The last tap on a handle of the opening (a press and release that did not move), to tell a double tap. */
  private lastTap: { piece: number; curve: number; end: string; at: number } | null = null;
  private pending: [number, number] | null = null;
  private readonly off: () => void;

  constructor(
    private readonly client: Host,
    private readonly getView: () => { scale: number; x: number; y: number },
    private readonly onDrag: (drag: DragInfo | null) => void,
    /**
     * Millimetres to add to a point of the screen, for the piece it is on, to get the point of the
     * table the core knows: the print preview draws the pieces elsewhere than the table does.
     */
    private readonly shift: (piece: number) => readonly [number, number] = () => [0, 0],
    private readonly now: () => number = () => performance.now(),
  ) {
    this.off = client.beforeFrame(() => this.flush());
  }

  get active(): boolean {
    return this.open !== null;
  }

  /** Begins the gesture on `hit`; `false` (nothing sent) while another gesture is open. */
  start(hit: TableHit, p: { x: number; y: number }): boolean {
    if (this.open !== null || clientGestureLocked(this.client)) return false;
    const gesture = this.client.beginGesture();
    const t = hit.target;
    const fromMm = t.type === 'edge' ? dropOf(this.client.getState()?.pattern.pieces ?? [], { kind: 'hem', piece: t.piece, curve: t.curve }) : null;
    this.open = { gesture, hit, fromMm, from: { x: p.x, y: p.y }, moved: false };
    this.client.dispatch({ type: 'patternPointer', phase: 'down', gesture, atMm: this.at(hit, p), target: hit.target });
    this.report(p);
    return true;
  }

  move(p: { x: number; y: number }): void {
    if (this.open === null) return;
    if (Math.hypot(p.x - this.open.from.x, p.y - this.open.from.y) >= 6) this.open.moved = true;
    // The slider of a zip and the handle of a slit wait for a real move: a finger that trembles is still a tap.
    if (!isOpening(this.open.hit.target) || this.open.moved) this.pending = this.at(this.open.hit, p);
    this.report(p);
  }

  end(p: { x: number; y: number }): void {
    if (this.open === null) return;
    const { gesture, hit, moved, from } = this.open;
    this.pending = null;
    this.open = null;
    const at = isOpening(hit.target) && !moved ? from : p;
    this.client.dispatch({ type: 'patternPointer', phase: 'up', gesture, atMm: this.at(hit, at), target: hit.target });
    this.onDrag(null);
    if (hit.target.type === 'spread') this.handleTap(hit.target, moved);
  }

  /**
   * A press on a handle of the opening that did not move is a tap; a second one on the same handle
   * soon after is the double tap that closes the edge back to ×1: one `setEdgeSpread` with `null`,
   * one step of Annulla of its own.
   */
  private handleTap(t: Extract<PatternTarget, { type: 'spread' }>, moved: boolean): void {
    const at = this.now();
    const last = this.lastTap;
    this.lastTap = null;
    if (moved) return;
    const key = { piece: t.edge.piece, curve: t.edge.curve, end: t.end, at };
    if (last !== null && last.piece === key.piece && last.curve === key.curve && at - last.at <= DOUBLE_TAP_MS) {
      // No lock check: the gesture that is still closing is our own `up`, sent just before.
      const gesture = this.client.beginGesture();
      this.client.dispatch({ type: 'edit', edit: { type: 'setEdgeSpread', edge: t.edge, ratio: null }, gesture });
      this.client.dispatch({ type: 'endGesture', gesture });
      return;
    }
    this.lastTap = key;
  }

  cancel(): void {
    if (this.open === null) return;
    const { gesture, hit } = this.open;
    this.pending = null;
    this.open = null;
    this.client.dispatch({ type: 'patternPointer', phase: 'cancel', gesture, atMm: [0, 0], target: hit.target });
    this.onDrag(null);
  }

  /** A tap on an edge that cannot be dragged: it only selects it (`down` and `up` together). */
  tap(hit: TableHit, p: { x: number; y: number }): void {
    if (this.open !== null || clientGestureLocked(this.client)) return;
    const gesture = this.client.beginGesture();
    const atMm = this.at(hit, p);
    this.client.dispatch({ type: 'patternPointer', phase: 'down', gesture, atMm, target: hit.target });
    this.client.dispatch({ type: 'patternPointer', phase: 'up', gesture, atMm, target: hit.target });
  }

  dispose(): void {
    this.off();
  }

  private at(hit: TableHit, p: { x: number; y: number }): [number, number] {
    const [x, y] = toMm(this.getView(), p);
    const t = hit.target;
    if (t.type === 'none') return [x, y];
    const [dx, dy] = this.shift(t.type === 'spread' ? t.edge.piece : t.piece);
    return [x + dx, y + dy];
  }

  private flush(): void {
    if (this.open === null || this.pending === null) return;
    const { gesture, hit } = this.open;
    this.client.dispatch({ type: 'patternPointer', phase: 'move', gesture, atMm: this.pending, target: hit.target });
    this.pending = null;
  }

  private report(p: { x: number; y: number }): void {
    const t = this.open?.hit.target;
    if (t === undefined || t.type === 'none' || t.type === 'piece') return;
    if (t.type === 'spread') {
      // At ×1 (and while refused) the number is empty and the chip is not drawn; the view is held all the same.
      this.onDrag({ kind: 'spread', piece: t.edge.piece, curve: t.edge.curve, x: p.x, y: p.y });
      return;
    }
    if (isOpening(t)) {
      this.onDrag({ kind: t.type === 'slit' ? 'slit' : 'zip', piece: t.piece, curve: t.curve, x: p.x, y: p.y });
      return;
    }
    const fromMm = this.open?.fromMm ?? null;
    this.onDrag({ kind: t.type === 'margin' ? 'margin' : 'hem', piece: t.piece, curve: t.curve, x: p.x, y: p.y, fromMm });
  }
}
