import type { Command, Event, InitFailure, UiUpdate } from '../generated';
import type { CoreClient, UiState } from './client';
import { Store } from './store';
// The module is produced by `npm run build:wasm` (ignored by git).
import init, { MouApp } from '../wasm/mou_wasm.js';

export type MouStatus = 'loading' | 'ready' | 'unsupported' | 'error';

export interface MouStatusDetail {
  status: MouStatus;
  adapter: string;
  backend: string;
  /** Developer-facing message, set for `unsupported` and `error`. */
  message: string;
}

/** Publishes the app status on `<html data-mou-status>` and as a `mou:status` event on `window`. */
export function publishStatus(status: MouStatus, extra: Partial<Omit<MouStatusDetail, 'status'>> = {}): void {
  document.documentElement.dataset.mouStatus = status;
  const detail: MouStatusDetail = { status, adapter: '', backend: '', message: '', ...extra };
  window.dispatchEvent(new CustomEvent<MouStatusDetail>('mou:status', { detail }));
}

/** The core could not start; `failure` is `null` when the rejection was not an `InitFailure`. */
export class InitError extends Error {
  constructor(
    readonly failure: InitFailure | null,
    message: string,
  ) {
    super(message);
  }
}

function parseFailure(e: unknown): InitError {
  const text = typeof e === 'string' ? e : e instanceof Error ? e.message : String(e);
  try {
    const v: unknown = JSON.parse(text);
    if (typeof v === 'object' && v !== null && 'kind' in v && 'detail' in v) {
      const failure = v as InitFailure;
      return new InitError(failure, `${failure.kind}: ${failure.detail}`);
    }
  } catch {
    // not JSON: fall through
  }
  return new InitError(null, text);
}

/**
 * The desktop smoke test (`MOU_SMOKE=1`, apps/desktop) sets `window.__MOU_SMOKE__` before the page
 * loads and reads these two counters from outside the app. Nothing is exposed otherwise.
 */
function exposeSmokeCounters(app: MouApp): void {
  if ((window as unknown as { __MOU_SMOKE__?: boolean }).__MOU_SMOKE__ !== true) return;
  (window as unknown as { __mouCounters: () => { rendered: number; gpuErrors: number } }).__mouCounters = () => ({
    rendered: app.renderedFrames(),
    gpuErrors: app.gpuErrors(),
  });
}

/** Set by `vite.config.ts`: `true` only in a build made with MOU_MEASURE=1 (`npm run measure:fall`). */
declare const __MOU_MEASURE__: boolean;

/** The measurement-only methods of the module, there only with its feature `measure` (M5-T12). */
interface MeasureApp {
  measureDrape(substeps: number, linkPasses: number, speed: number): void;
  measureStep(mm: number): void;
  setGpuTiming(on: boolean): void;
  fallSample(out: Float64Array): void;
}

/**
 * `__mouE2E.measure`: the measurement-only methods of the core (M4-T16b), outside the typed
 * protocol of the UI. Only in a build made with MOU_MEASURE=1, as the methods themselves: the
 * product has neither (M4-1 review m5).
 */
function measureHook(app: MouApp): unknown {
  if (!__MOU_MEASURE__) return undefined;
  const m = app as unknown as MeasureApp;
  return {
    /** Substeps and link passes of a step of the fall, and its speed (1/4 to 4; D94a). */
    drape: (substeps: number, linkPasses: number, speed: number) => m.measureDrape(substeps, linkPasses, speed),
    /** The step of the cloth in mm in place of the product's 15 (M4-T28): meshed and posed anew. */
    step: (mm: number) => m.measureStep(mm),
    /** GPU timings with the overlay off. */
    gpuTiming: (on: boolean) => m.setGpuTiming(on),
    /** `[steps, restAt, serial, solveMs, solvePasses, gpuMs]` into `out` (see `MouApp.fallSample`). */
    sample: (out: Float64Array) => m.fallSample(out),
  };
}

/**
 * The end-to-end tests (apps/web/e2e) load the page with `?e2e=1` and read the state the core
 * sent, and send commands, through this hook. Nothing is exposed otherwise. `measure` only in a
 * measurement build ([`measureHook`]).
 */
function exposeE2eHook(client: WasmClient, app: MouApp): void {
  if (new URLSearchParams(window.location.search).get('e2e') !== '1') return;
  let exported: Event | null = null;
  client.onEvent((e) => {
    if (e.type === 'exportReady' || (e.type === 'commandRejected' && e.reason === 'notPrintable')) exported = e;
  });
  // What the handles send, and in which frame: a drag must stay at one command per frame.
  const sent: { type: string; frame: number }[] = [];
  let frame = 0;
  client.beforeFrame(() => frame++);
  const send = app.dispatch.bind(app);
  app.dispatch = (json) => {
    sent.push({ type: (JSON.parse(json) as Command).type, frame });
    send(json);
  };
  (window as unknown as { __mouE2E: unknown }).__mouE2E = {
    state: () => client.getState(),
    dispatch: (cmd: Command) => client.dispatch(cmd),
    patternGeometry: () => client.getPatternGeometry(),
    /** The outcome of the last `exportPdf`: its `exportReady` event, or its `notPrintable` rejection. */
    lastExport: () => exported,
    /** The bytes of the last export as a plain array (Playwright serializes it), once. */
    takeExport: () => Array.from(client.takeExport()),
    /** The project file of the last `saveDocument`, once. */
    takeDocument: () => client.takeDocument(),
    /** The commands sent since the last call, each with the number of its frame. */
    takeSent: () => sent.splice(0),
    measure: measureHook(app),
  };
}

/** Client backed by the WASM core. Owns the canvas and drives the frame loop (D7). */
export class WasmClient implements CoreClient {
  private readonly store = new Store();
  private raf = 0;
  private resized = false;
  /** `renderedFrames()` at the last resize: `ready` needs a frame drawn after it. */
  private renderedAtResize = 0;
  private announced = false;
  private destroyed = false;
  private gesture = 0;
  private gpuReported = false;
  private readonly beforeFrameListeners = new Set<() => void>();
  /** Copy of the core's table geometry, and the `pattern.revision` it belongs to. */
  private patternGeometry: Float32Array = new Float32Array(0);
  private patternRevision: number | null = null;

  private constructor(
    private readonly app: MouApp,
    readonly canvas: HTMLCanvasElement,
  ) {}

  /** Loads the module and creates the core. Rejects with an `InitError`. */
  static async create(canvas: HTMLCanvasElement): Promise<WasmClient> {
    let app: MouApp;
    try {
      await init();
      app = await MouApp.create(canvas);
    } catch (e) {
      throw parseFailure(e);
    }
    const client = new WasmClient(app, canvas);
    client.raf = requestAnimationFrame(client.tick);
    exposeSmokeCounters(app);
    exposeE2eHook(client, app);
    return client;
  }

  private tick = (now: number): void => {
    if (this.destroyed) return;
    try {
      for (const l of [...this.beforeFrameListeners]) l();
      const json = this.app.frame(now);
      if (json !== undefined) {
        const update = JSON.parse(json) as UiUpdate;
        // Before the store notifies anyone: the geometry must match the section it gets.
        // One copy per new revision of the buffer, never per frame (D40).
        const revision = update.pattern?.revision;
        if (revision !== undefined && revision !== this.patternRevision) {
          this.patternGeometry = this.app.patternGeometry();
          this.patternRevision = revision;
        }
        this.store.apply(update);
      }
      this.reportGpuLoss();
      // After a resize the frame above has drawn at the real size (even without an update).
      this.maybeAnnounce();
    } catch (e) {
      // A panic in wasm is an abort: from here on every call into the core throws.
      const message = e instanceof Error ? e.message : String(e);
      publishStatus('error', { message });
      console.error(e);
      this.store.fail(message);
      return; // stop the loop: the core is in an unknown state
    }
    this.raf = requestAnimationFrame(this.tick);
  };

  /** The core stops drawing after a device or surface loss; the UI shows the error panel. */
  private reportGpuLoss(): void {
    const status = this.store.getState()?.system.gpuStatus;
    if (this.gpuReported || status === undefined || status === 'ok') return;
    this.gpuReported = true;
    publishStatus('error', { message: `gpu ${status}` });
  }

  /** `ready` only after a frame was really drawn and presented at the real size. */
  private maybeAnnounce(): void {
    if (this.announced || this.gpuReported || !this.resized) return;
    if (this.app.renderedFrames() <= this.renderedAtResize) return;
    const s = this.store.getState();
    if (s === null) return;
    this.announced = true;
    publishStatus('ready', { adapter: s.system.adapterName, backend: s.system.backend });
  }

  dispatch(cmd: Command): void {
    this.app.dispatch(JSON.stringify(cmd));
  }
  subscribe = this.store.subscribe;
  getState = (): UiState | null => this.store.getState();
  getRevision = (): number => this.store.getRevision();
  getPatternGeometry = (): Float32Array => this.patternGeometry;
  takeExport = (): Uint8Array => this.app.takeExport();
  takeDocument = (): string => this.app.takeDocument();
  getFailure = (): string | null => this.store.getFailure();
  beginGesture(): number {
    return ++this.gesture;
  }
  beforeFrame = (listener: () => void): (() => void) => {
    this.beforeFrameListeners.add(listener);
    return () => this.beforeFrameListeners.delete(listener);
  };
  onEvent = (listener: (e: Event) => void): (() => void) => this.store.onEvent(listener);

  resize(widthPx: number, heightPx: number, scale: number): void {
    if (this.destroyed) return;
    this.app.resize(widthPx, heightPx, scale);
    this.renderedAtResize = this.app.renderedFrames();
    this.resized = true;
  }

  destroy(): void {
    this.destroyed = true;
    delete (window as unknown as { __mouE2E?: unknown }).__mouE2E;
    cancelAnimationFrame(this.raf);
    this.app.free();
  }
}
