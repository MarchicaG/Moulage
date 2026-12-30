import type { Command, GestureId, Measurement } from '../generated';

/**
 * The gesture of one slider drag (or one keyboard step), as D23 wants it:
 * - the first change opens a gesture with a new id and every change joins it;
 * - the release closes it with `endGesture`, keeping the value;
 * - `blur`, `pointercancel`, `lostpointercapture` and a hidden page close it the same way
 *   (`interrupt`): the user did not ask to throw the value away;
 * - Esc cancels it (`cancelGesture`) and mutes the rest of the drag, which the browser keeps
 *   delivering until the pointer is released.
 *
 * Pure: the component wires the DOM events to the four methods.
 */
export class SliderGesture {
  private gesture: GestureId | null = null;
  private muted = false;

  constructor(
    private readonly newGesture: () => GestureId,
    private readonly emit: (cmd: Command) => void,
  ) {}

  /** The gesture currently open, if any. */
  get open(): GestureId | null {
    return this.gesture;
  }

  /** A new press or key starts listening again after an Esc. */
  resume(): void {
    this.muted = false;
  }

  /**
   * The slider produced a value (`input` event). Returns `false` when the value is ignored (the
   * rest of a drag cancelled with Esc): the control must not follow it.
   */
  change(key: Measurement, valueMm: number): boolean {
    if (this.muted) return false;
    this.gesture ??= this.newGesture();
    this.emit({ type: 'edit', edit: { type: 'setMeasurement', key, valueMm }, gesture: this.gesture });
    return true;
  }

  /** The drag ended (native `change`, `pointerup`): the value stays. */
  release(): void {
    this.close();
    this.muted = false;
  }

  /** `blur`, `pointercancel`, `lostpointercapture`, hidden page: the value stays, the gesture closes. */
  interrupt(): void {
    this.close();
  }

  /** Esc: back to the value before the drag. Returns `false` when no gesture was open. */
  cancel(): boolean {
    const g = this.gesture;
    if (g === null) return false;
    this.gesture = null;
    this.muted = true;
    this.emit({ type: 'cancelGesture', gesture: g });
    return true;
  }

  private close(): void {
    const g = this.gesture;
    if (g === null) return;
    this.gesture = null;
    this.emit({ type: 'endGesture', gesture: g });
  }
}
