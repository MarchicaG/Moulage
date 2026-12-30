import type { CoreClient } from '../core/client';
import type { GestureId, FlounceSpec, FlounceView } from '../generated';
import { FLOUNCE_DEPTH_MAX_MM, FLOUNCE_DEPTH_MIN_MM, FLOUNCE_DEPTH_STEP_MM, FLOUNCE_FULLNESS_MAX, FLOUNCE_FULLNESS_MIN } from '../generated';
import { clientGestureLocked } from '../ui/gestureLock';
import type { TableHit } from './tablePointer';

/** Which of the two values of the flounce a handle changes: how deep it is, or how many waves it has. */
export type FlouncePart = 'depth' | 'waves';

type Host = Pick<CoreClient, 'dispatch' | 'getState' | 'beginGesture' | 'beforeFrame'>;

/** The finest change of the waves a handle makes. */
export const WAVES_STEP = 0.1;

const clamp = (x: number, min: number, max: number): number => Math.min(max, Math.max(min, x));
const same = (a: FlounceSpec, b: FlounceSpec): boolean => a.depthMm === b.depthMm && a.fullness === b.fullness;

/** The nearest flounce a handle can ask for: within the limits of the core, on the steps of the handles. */
export function handleSpec({ depthMm, fullness }: FlounceSpec): FlounceSpec {
  return {
    depthMm: clamp(Math.round(depthMm / FLOUNCE_DEPTH_STEP_MM) * FLOUNCE_DEPTH_STEP_MM, FLOUNCE_DEPTH_MIN_MM, FLOUNCE_DEPTH_MAX_MM),
    fullness: clamp(Math.round(fullness * 10) / 10, FLOUNCE_FULLNESS_MIN, FLOUNCE_FULLNESS_MAX),
  };
}

/**
 * One drag of a handle of the flounce, on the table or beside the body: at most one `setFlounce` per frame, and
 * none while the value stays the same; all of them are one step of Annulla. A press that changes nothing sends
 * nothing.
 */
export class FlounceGesture {
  private open: { curve: number; from: FlounceSpec; sent: FlounceSpec; want: FlounceSpec; gesture: GestureId | null } | null = null;
  private readonly off: () => void;

  constructor(private readonly client: Host) {
    this.off = client.beforeFrame(() => this.flush());
  }

  get active(): boolean {
    return this.open !== null;
  }

  begin(flounce: Pick<FlounceView, 'curve' | 'depthMm' | 'askedFullness'>): void {
    this.end();
    const from = { depthMm: flounce.depthMm, fullness: flounce.askedFullness };
    this.open = { curve: flounce.curve, from, sent: from, want: from, gesture: null };
  }

  /** The handle `part` is at `value`; the other value is that of the start of the drag. */
  to(part: FlouncePart, value: number): void {
    if (this.open === null) return;
    const { from } = this.open;
    this.open.want = handleSpec(part === 'depth' ? { ...from, depthMm: value } : { ...from, fullness: value });
  }

  /** What the drag started from. */
  get from(): FlounceSpec | null {
    return this.open?.from ?? null;
  }

  end(): void {
    this.flush();
    const gesture = this.open?.gesture ?? null;
    this.open = null;
    if (gesture !== null) this.client.dispatch({ type: 'endGesture', gesture });
  }

  /** Back to the flounce before the drag. */
  cancel(): void {
    const gesture = this.open?.gesture ?? null;
    this.open = null;
    if (gesture !== null) this.client.dispatch({ type: 'cancelGesture', gesture });
  }

  dispose(): void {
    this.end();
    this.off();
  }

  private flush(): void {
    const { open } = this;
    if (open === null || same(open.want, open.sent)) return;
    open.gesture ??= this.client.beginGesture();
    open.sent = open.want;
    this.client.dispatch({ type: 'setFlounce', curve: open.curve, flounce: open.want, gesture: open.gesture });
  }
}

/** How far the handle of the waves goes from the least to the most, px of the screen: the same at every zoom, and short enough for a phone. */
export const WAVES_TRAVEL_PX = 120;

/** The way each handle goes on the table, a unit vector each. */
export interface FlounceAxes {
  out: readonly [number, number];
  side: readonly [number, number];
}

/** Where the finger is on the table, for the number beside it; `null` at the end. */
export interface FlounceDragInfo {
  part: FlouncePart;
  x: number;
  y: number;
}

interface Px {
  x: number;
  y: number;
}

/** The two handles on the ring of the table: how far the finger goes along the way of its handle is the change. */
export class FlounceTableDrag {
  private readonly gesture: FlounceGesture;
  private open: { part: FlouncePart; at: Px; axis: readonly [number, number]; moved: boolean } | null = null;

  constructor(
    private readonly client: Host,
    private readonly getView: () => { scale: number },
    private readonly axes: () => FlounceAxes | null,
    private readonly onDrag: (drag: FlounceDragInfo | null) => void,
    /** A press that did not move. */
    private readonly onTap: () => void,
  ) {
    this.gesture = new FlounceGesture(client);
  }

  get active(): boolean {
    return this.open !== null;
  }

  start(hit: TableHit, p: Px): boolean {
    const flounce = this.client.getState()?.pattern.flounces?.[0];
    const axes = this.axes();
    if (hit.flounce === undefined || flounce === undefined || axes === null || clientGestureLocked(this.client)) return false;
    this.open = { part: hit.flounce, at: { x: p.x, y: p.y }, axis: hit.flounce === 'depth' ? axes.out : axes.side, moved: false };
    this.gesture.begin(flounce);
    return true;
  }

  move(p: Px): void {
    const { from } = this.gesture;
    if (this.open === null || from === null) return;
    const { part, at, axis } = this.open;
    // A finger that trembles is still a tap.
    if (!this.open.moved && Math.hypot(p.x - at.x, p.y - at.y) < 6) return;
    this.open.moved = true;
    const px = (p.x - at.x) * axis[0] + (p.y - at.y) * axis[1];
    if (part === 'depth') this.gesture.to(part, from.depthMm + px / this.getView().scale);
    else this.gesture.to(part, from.fullness + (px / WAVES_TRAVEL_PX) * (FLOUNCE_FULLNESS_MAX - FLOUNCE_FULLNESS_MIN));
    this.onDrag({ part, x: p.x, y: p.y });
  }

  end(p: Px): void {
    if (this.open === null) return;
    this.move(p);
    const { moved } = this.open;
    this.open = null;
    this.gesture.end();
    this.onDrag(null);
    if (!moved) this.onTap();
  }

  cancel(): void {
    if (this.open === null) return;
    this.open = null;
    this.gesture.cancel();
    this.onDrag(null);
  }

  dispose(): void {
    this.cancel();
    this.gesture.dispose();
  }
}
