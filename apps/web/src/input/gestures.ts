import type { Command, GestureId, Mode, PointerDevice, PointerRole } from '../generated';

/**
 * Gesture interpretation for the canvas (D26). Pure: no DOM, no clock, no geometry of the body.
 * `pointer.ts` turns DOM events into the samples below; this module turns samples into commands.
 *
 * What the UI decides is the device and the *intention* (tool, orbit, pan, zoom). Picking, hit
 * tests, snapping and the "drag from the background orbits" rule belong to the core.
 *
 * Contract with the core (D23):
 * - every `pointerdown` gets a new gesture id, even when it never reaches the core (a second
 *   finger, an ignored touch): ids are cheap, reuse is not allowed;
 * - at most one `pointer move`, one `hover`, one `cameraPan`, one `cameraZoom` and one
 *   `cameraOrbit` per frame: samples are kept and `flush()` sends the last ones;
 * - `up` and `cancel` first send the move still waiting, so the core sees the last position.
 */

/** One pointer event, normalised: coordinates in CSS px relative to the canvas. */
export interface PointerSample {
  /** `PointerEvent.pointerId`. */
  readonly id: number;
  readonly device: PointerDevice;
  /** `PointerEvent.button` (on `down`). */
  readonly button: number;
  /** `PointerEvent.buttons`. */
  readonly buttons: number;
  readonly x: number;
  readonly y: number;
  readonly alt: boolean;
  readonly shift: boolean;
  /** `PointerEvent.timeStamp`, ms. */
  readonly time: number;
  /** The event target is the canvas (hover only counts there). */
  readonly onCanvas: boolean;
}

/** A wheel event, or a trackpad pinch (which browsers report as a wheel with `ctrlKey`). */
export interface WheelSample {
  readonly x: number;
  readonly y: number;
  readonly deltaY: number;
  /** `WheelEvent.deltaMode`: 0 pixels, 1 lines, 2 pages. */
  readonly deltaMode: number;
  readonly ctrl: boolean;
}

export interface GestureEnv {
  /** The mode the core is in (`interaction.mode`). */
  mode(): Mode;
  /** A garment is worn and shown: in Corpo the core may take the cloth under a press (D160). */
  clothOn(): boolean;
  /** A new gesture id, never used before (the client assigns them). */
  newGesture(): GestureId;
  emit(cmd: Command): void;
}

/** A pen counts as "near" this long after its last event even without a leave event (ms). */
export const PEN_NEAR_MS = 3000;
/** Exponent of a wheel notch: factor = exp(-deltaY * gain). A mouse notch (100 px) is about 14%. */
export const WHEEL_GAIN = 0.0015;
/** A trackpad pinch arrives as small `ctrl` wheel deltas, so it needs a larger gain. */
export const PINCH_WHEEL_GAIN = 0.01;
/** A wheel `deltaMode` line or page expressed in px. */
const WHEEL_LINE_PX = 16;
const WHEEL_PAGE_PX = 400;
/** One frame cannot zoom by more than this factor (or its inverse). */
const MAX_ZOOM_STEP = 4;
/** A zoom factor this close to 1 is float noise from two fingers moving one after the other. */
const ZOOM_EPSILON = 1e-4;

interface Single {
  readonly id: number;
  readonly device: PointerDevice;
  readonly role: PointerRole;
  readonly gesture: GestureId;
  x: number;
  y: number;
}

interface PendingMove {
  x: number;
  y: number;
}

interface Pair {
  cx: number;
  cy: number;
  dist: number;
}

const BUTTON_LEFT = 0;
const BUTTON_MIDDLE = 1;
const BUTTON_RIGHT = 2;

/** Turns pointer, wheel and strip samples into commands. One instance per canvas. */
export class GestureController {
  /** The pointer gesture the core knows about, if any. */
  private single: Single | null = null;
  /** Touches currently down and accepted (at most two). */
  private readonly touches = new Map<number, { x: number; y: number }>();
  private pair: Pair | null = null;
  /** Pointers whose events are ignored until they end (rejected, or cancelled by Esc). */
  private readonly ignored = new Set<number>();

  private penSeen = false;
  private penNear = false;
  private penTime = 0;

  private hovering = false;

  private pendingMove: PendingMove | null = null;
  private pendingHover: { x: number; y: number; device: PointerDevice } | null = null;
  private pendingOrbitX = 0;
  private pendingPanX = 0;
  private pendingPanY = 0;
  private pendingZoom = 1;
  private zoomX = 0;
  private zoomY = 0;
  private hasPendingCamera = false;

  constructor(private readonly env: GestureEnv) {}

  /** `true` while a pointer gesture is open in the core or two fingers drive the camera. */
  get active(): boolean {
    return this.single !== null || this.pair !== null;
  }

  /** `true` once a pen has been seen: from then on a single finger navigates (D26). */
  get penHasBeenSeen(): boolean {
    return this.penSeen;
  }

  /** `true` when `flush()` has something to send. */
  hasPending(): boolean {
    return this.pendingMove !== null || this.pendingHover !== null || this.hasPendingCamera;
  }

  // ---- pointer events -------------------------------------------------------------------------

  down(e: PointerSample): void {
    this.notePen(e);
    // Every pointerdown opens a gesture with a new id, whatever happens to it afterwards.
    const gesture = this.env.newGesture();
    this.pendingHover = null;
    this.ignored.delete(e.id);

    if (e.device === 'touch') {
      if (this.isPenNear(e.time) || (this.single !== null && this.single.device !== 'touch') || this.touches.size >= 2) {
        this.ignored.add(e.id);
        return;
      }
      this.touches.set(e.id, { x: e.x, y: e.y });
      if (this.touches.size === 2) {
        // The first finger was a gesture of the core (tool or orbit): it ends without effect.
        this.cancelSingle();
        this.startPair();
        return;
      }
      this.startSingle(e, this.touchRole(), gesture);
      return;
    }

    if (e.device === 'pen') {
      // A pen wins over fingers that are down: they were a palm or a first guess.
      this.cancelSingle();
      this.pair = null;
    } else if (this.single !== null) {
      this.ignored.add(e.id);
      return;
    }
    const role = e.device === 'pen' ? this.penRole(e) : this.mouseRole(e);
    if (role === null) {
      this.ignored.add(e.id);
      return;
    }
    this.startSingle(e, role, gesture);
  }

  move(e: PointerSample): void {
    this.notePen(e);

    if (e.device === 'touch') {
      // Rejected touches are not in the map; one cancelled by Esc is, so a later pair starts right.
      const t = this.touches.get(e.id);
      if (t === undefined) return;
      t.x = e.x;
      t.y = e.y;
      if (this.pair !== null) this.movePair();
      else if (this.single?.id === e.id) this.setPendingMove(e);
      return;
    }

    if (this.ignored.has(e.id)) return;
    if (this.single?.id === e.id) {
      this.setPendingMove(e);
      return;
    }
    // Hover: no pointer gesture is open, a mouse without buttons or a pen in range, on the canvas.
    if (this.single !== null || !e.onCanvas || e.buttons !== 0) return;
    // The core lights a hover in Linee and Pezzi; in Corpo only the garment worn has one.
    if (this.env.mode() === 'body' && !this.env.clothOn()) return;
    this.pendingHover = { x: e.x, y: e.y, device: e.device };
  }

  up(e: PointerSample): void {
    this.notePen(e);
    // One finger of a pair lifted: the other does nothing until it lifts too.
    if (this.touches.delete(e.id)) this.pair = null;
    if (this.ignored.delete(e.id)) return;
    const s = this.single;
    if (s?.id !== e.id) return;
    this.flushMove();
    this.single = null;
    this.env.emit({ type: 'pointer', phase: 'up', xPx: e.x, yPx: e.y, role: s.role, device: s.device, gesture: s.gesture });
  }

  /** `pointercancel` and `lostpointercapture`: the gesture is reverted (D23). */
  cancel(id: number): void {
    if (this.touches.delete(id)) this.pair = null;
    if (this.ignored.delete(id)) return;
    if (this.single?.id === id) this.cancelSingle();
  }

  /** The pointer left the canvas (or the pen left its range). */
  leave(device: PointerDevice): void {
    if (this.single !== null) return; // captured: the gesture goes on outside the canvas
    this.pendingHover = null;
    if (this.hovering) {
      this.hovering = false;
      this.env.emit({ type: 'hoverEnd' });
    }
    if (device === 'pen') this.penNear = false;
  }

  /** The pen left the digitiser range (or the page): new touches count again. */
  penLeft(): void {
    this.penNear = false;
  }

  /** `blur` and a hidden page: everything open is cancelled and nothing is left half done. */
  reset(): void {
    this.cancelSingle();
    this.pair = null;
    this.touches.clear();
    this.ignored.clear();
    this.pendingMove = null;
    this.pendingHover = null;
    this.pendingOrbitX = 0;
    this.pendingPanX = 0;
    this.pendingPanY = 0;
    this.pendingZoom = 1;
    this.hasPendingCamera = false;
    this.penNear = false;
    if (this.hovering) {
      this.hovering = false;
      this.env.emit({ type: 'hoverEnd' });
    }
  }

  /** Esc: cancels the open pointer gesture. Returns `false` when there was none. */
  escape(): boolean {
    const s = this.single;
    if (s === null) return false;
    this.ignored.add(s.id); // the rest of the drag does nothing
    this.cancelSingle();
    return true;
  }

  // ---- wheel and strip ------------------------------------------------------------------------

  /** Wheel or trackpad pinch: zoom on the cursor. */
  wheel(e: WheelSample): void {
    const px = e.deltaMode === 1 ? e.deltaY * WHEEL_LINE_PX : e.deltaMode === 2 ? e.deltaY * WHEEL_PAGE_PX : e.deltaY;
    const gain = e.ctrl ? PINCH_WHEEL_GAIN : WHEEL_GAIN;
    this.addZoom(Math.exp(-px * gain), e.x, e.y);
  }

  /** The "ruota" strip: a horizontal drag of `dxPx` orbits sideways. */
  orbitStrip(dxPx: number): void {
    if (dxPx === 0 || !Number.isFinite(dxPx)) return;
    this.pendingOrbitX += dxPx;
    this.hasPendingCamera = true;
  }

  // ---- frame ----------------------------------------------------------------------------------

  /** Sends what was collected since the last call: once per frame. */
  flush(): void {
    if (this.hasPendingCamera) {
      this.hasPendingCamera = false;
      if (this.pendingOrbitX !== 0) {
        this.env.emit({ type: 'cameraOrbit', dxPx: this.pendingOrbitX, dyPx: 0 });
        this.pendingOrbitX = 0;
      }
      if (this.pendingPanX !== 0 || this.pendingPanY !== 0) {
        this.env.emit({ type: 'cameraPan', dxPx: this.pendingPanX, dyPx: this.pendingPanY });
        this.pendingPanX = 0;
        this.pendingPanY = 0;
      }
      // Below the threshold the factor keeps adding up (a slow pinch), noise is not sent.
      if (Math.abs(this.pendingZoom - 1) > ZOOM_EPSILON) {
        this.env.emit({ type: 'cameraZoom', factor: this.pendingZoom, xPx: this.zoomX, yPx: this.zoomY });
        this.pendingZoom = 1;
      }
    }
    this.flushMove();
    const h = this.pendingHover;
    if (h !== null) {
      this.pendingHover = null;
      this.hovering = true;
      this.env.emit({ type: 'hover', xPx: h.x, yPx: h.y, device: h.device });
    }
  }

  // ---- internals ------------------------------------------------------------------------------

  private notePen(e: PointerSample): void {
    if (e.device !== 'pen') return;
    this.penSeen = true;
    this.penNear = true;
    this.penTime = e.time;
  }

  private isPenNear(time: number): boolean {
    return this.penNear && time - this.penTime < PEN_NEAR_MS;
  }

  private toolOrOrbit(): PointerRole {
    // Linee and Pezzi: the core tells a tap from a drag (in Pezzi a drag orbits, a tap acts).
    // Corpo with a garment on: the core tells the cloth, which is pulled, from the rest.
    return this.env.mode() === 'body' && !this.env.clothOn() ? 'orbit' : 'tool';
  }

  /** One finger: the tool until a pen has been seen, then navigation (D26). In Corpo the cloth or the orbit. */
  private touchRole(): PointerRole {
    return this.penSeen ? 'orbit' : this.toolOrOrbit();
  }

  private penRole(e: PointerSample): PointerRole | null {
    return e.button === BUTTON_LEFT ? this.toolOrOrbit() : null;
  }

  private mouseRole(e: PointerSample): PointerRole | null {
    switch (e.button) {
      case BUTTON_LEFT:
        // Alt+left is the right button for trackpads; Shift+left is the middle one (not in D26).
        if (e.alt) return 'orbit';
        if (e.shift) return 'pan';
        return this.toolOrOrbit();
      case BUTTON_MIDDLE:
        return 'pan';
      case BUTTON_RIGHT:
        return 'orbit';
      default:
        return null;
    }
  }

  private startSingle(e: PointerSample, role: PointerRole, gesture: GestureId): void {
    this.single = { id: e.id, device: e.device, role, gesture, x: e.x, y: e.y };
    this.pendingMove = null;
    this.env.emit({ type: 'pointer', phase: 'down', xPx: e.x, yPx: e.y, role, device: e.device, gesture });
  }

  private setPendingMove(e: PointerSample): void {
    const s = this.single;
    if (s === null) return;
    s.x = e.x;
    s.y = e.y;
    this.pendingMove = { x: e.x, y: e.y };
  }

  private flushMove(): void {
    const s = this.single;
    const m = this.pendingMove;
    this.pendingMove = null;
    if (s === null || m === null) return;
    this.env.emit({ type: 'pointer', phase: 'move', xPx: m.x, yPx: m.y, role: s.role, device: s.device, gesture: s.gesture });
  }

  /** Ends the pointer gesture of the core without keeping its effect. */
  private cancelSingle(): void {
    const s = this.single;
    if (s === null) return;
    this.pendingMove = null;
    this.single = null;
    this.env.emit({ type: 'pointer', phase: 'cancel', xPx: s.x, yPx: s.y, role: s.role, device: s.device, gesture: s.gesture });
  }

  private startPair(): void {
    this.pair = this.pairState();
  }

  /** Centroid and distance of the two touches. */
  private pairState(): Pair | null {
    if (this.touches.size !== 2) return null;
    const it = this.touches.values();
    const a = it.next().value;
    const b = it.next().value;
    if (a === undefined || b === undefined) return null;
    return { cx: (a.x + b.x) / 2, cy: (a.y + b.y) / 2, dist: Math.hypot(a.x - b.x, a.y - b.y) };
  }

  /** Two fingers: the centroid pans, the spread zooms around the centroid. */
  private movePair(): void {
    const prev = this.pair;
    const now = this.pairState();
    if (prev === null || now === null) return;
    this.pair = now;
    const dx = now.cx - prev.cx;
    const dy = now.cy - prev.cy;
    if (dx !== 0 || dy !== 0) {
      this.pendingPanX += dx;
      this.pendingPanY += dy;
      this.hasPendingCamera = true;
    }
    if (prev.dist > 0 && now.dist > 0 && now.dist !== prev.dist) {
      this.addZoom(now.dist / prev.dist, now.cx, now.cy);
    }
  }

  private addZoom(factor: number, x: number, y: number): void {
    if (Number.isNaN(factor)) return;
    const z = Math.min(MAX_ZOOM_STEP, Math.max(1 / MAX_ZOOM_STEP, this.pendingZoom * factor));
    this.pendingZoom = z;
    this.zoomX = x;
    this.zoomY = y;
    this.hasPendingCamera = true;
  }
}
