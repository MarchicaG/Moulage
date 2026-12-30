import type { CoreClient } from '../core/client';
import type { PointerDevice } from '../generated';
import { clothShown } from '../ui/wornLogic';
import { GestureController, type PointerSample, type WheelSample } from './gestures';

function deviceOf(e: PointerEvent): PointerDevice {
  return e.pointerType === 'touch' ? 'touch' : e.pointerType === 'pen' ? 'pen' : 'mouse';
}

/**
 * Connects a canvas to the gesture logic: DOM events in, commands to the client out.
 *
 * - Pointer events for mouse, touch and pen; the pointer is captured on `pointerdown` (inside a
 *   `try`: it throws if the pointer is already gone) and the rest of the gesture is listened to
 *   on `window`, so it ends correctly even when the capture did not work.
 * - `touch-action: none` on the canvas, no context menu, no text selection, no page zoom.
 * - `pointercancel`, `lostpointercapture`, `blur` and a hidden page cancel the open gesture (D23).
 * - Moves, hovers and camera deltas are collected and sent once per animation frame.
 */
export class InputHub {
  readonly controller: GestureController;
  private raf = 0;
  private canvas: HTMLCanvasElement | null = null;

  constructor(private readonly client: CoreClient) {
    this.controller = new GestureController({
      mode: () => client.getState()?.interaction.mode ?? 'body',
      clothOn: () => clothShown(client.getState()?.drape.state),
      newGesture: () => client.beginGesture(),
      // After a fatal failure the core no longer answers: input is dropped, not thrown at.
      emit: (cmd) => {
        if (client.getFailure() === null) client.dispatch(cmd);
      },
    });
  }

  /** The "ruota" strip drags through here: one orbit command per frame. */
  orbitStrip(dxPx: number): void {
    this.controller.orbitStrip(dxPx);
    this.schedule();
  }

  /** Esc: cancels the open pointer gesture. `false` when there was none. */
  escape(): boolean {
    return this.controller.escape();
  }

  /** Cancels whatever is open (blur, hidden page, unmount). */
  reset(): void {
    this.controller.reset();
  }

  /**
   * Sends what was collected right before the core's frame, in the same animation frame: the
   * core's `requestAnimationFrame` runs before the UI's own, which would delay a move by one
   * frame. Returns the function that stops it.
   */
  connectFrame(): () => void {
    return this.client.beforeFrame(() => {
      if (this.controller.hasPending()) this.controller.flush();
    });
  }

  /** Starts listening to `canvas`. Returns the function that stops it. */
  attach(canvas: HTMLCanvasElement): () => void {
    this.canvas = canvas;
    const c = this.controller;
    const ac = new AbortController();
    const { signal } = ac;
    const disconnectFrame = this.connectFrame();

    // CSS also says it; set here so the canvas is right even without the stylesheet.
    canvas.style.touchAction = 'none';
    canvas.style.userSelect = 'none';
    canvas.style.setProperty('-webkit-touch-callout', 'none');

    const sample = (e: PointerEvent): PointerSample => {
      const r = canvas.getBoundingClientRect();
      return {
        id: e.pointerId,
        device: deviceOf(e),
        button: e.button,
        buttons: e.buttons,
        x: e.clientX - r.left,
        y: e.clientY - r.top,
        alt: e.altKey,
        shift: e.shiftKey,
        time: e.timeStamp,
        onCanvas: e.target === canvas,
      };
    };

    canvas.addEventListener(
      'pointerdown',
      (e) => {
        try {
          canvas.setPointerCapture(e.pointerId);
        } catch {
          // The pointer is gone already, or capture is not available: window listeners cover it.
        }
        e.preventDefault();
        c.down(sample(e));
        this.schedule();
      },
      { signal },
    );
    canvas.addEventListener(
      'pointerleave',
      (e) => {
        c.leave(deviceOf(e));
        this.schedule();
      },
      { signal },
    );
    canvas.addEventListener('contextmenu', (e) => e.preventDefault(), { signal });
    canvas.addEventListener('selectstart', (e) => e.preventDefault(), { signal });
    canvas.addEventListener('dragstart', (e) => e.preventDefault(), { signal });
    canvas.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault(); // no page scroll, and no page zoom on ctrl+wheel or a trackpad pinch
        const r = canvas.getBoundingClientRect();
        const w: WheelSample = {
          x: e.clientX - r.left,
          y: e.clientY - r.top,
          deltaY: e.deltaY,
          deltaMode: e.deltaMode,
          ctrl: e.ctrlKey,
        };
        c.wheel(w);
        this.schedule();
      },
      { signal, passive: false },
    );

    // Captured pointers bubble to the window, so these also hear a drag that left the canvas.
    window.addEventListener(
      'pointermove',
      (e) => {
        c.move(sample(e));
        this.schedule();
      },
      { signal },
    );
    window.addEventListener(
      'pointerup',
      (e) => {
        c.up(sample(e));
        this.schedule();
      },
      { signal },
    );
    window.addEventListener(
      'pointercancel',
      (e) => {
        c.cancel(e.pointerId);
        this.schedule();
      },
      { signal },
    );
    window.addEventListener(
      'lostpointercapture',
      (e) => {
        // After a normal `pointerup` the gesture is closed already and this does nothing.
        if (e.target === canvas) c.cancel(e.pointerId);
        this.schedule();
      },
      { signal },
    );
    // A pen leaving the digitiser range or the page: `pointerout` with no new target.
    window.addEventListener(
      'pointerout',
      (e) => {
        if (e.pointerType === 'pen' && e.relatedTarget === null) c.penLeft();
      },
      { signal },
    );
    window.addEventListener('blur', () => c.reset(), { signal });
    document.addEventListener(
      'visibilitychange',
      () => {
        if (document.visibilityState === 'hidden') c.reset();
      },
      { signal },
    );
    // Safari's own pinch gesture would zoom the page.
    for (const type of ['gesturestart', 'gesturechange', 'gestureend']) {
      document.addEventListener(type, (e) => e.preventDefault(), { signal });
    }

    return () => {
      ac.abort();
      disconnectFrame();
      cancelAnimationFrame(this.raf);
      this.raf = 0;
      c.reset();
      this.canvas = null;
    };
  }

  private schedule(): void {
    if (this.raf !== 0 || this.canvas === null || !this.controller.hasPending()) return;
    this.raf = requestAnimationFrame(this.frame);
  }

  private frame = (): void => {
    this.raf = 0;
    this.controller.flush();
  };
}
