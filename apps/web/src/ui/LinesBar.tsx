import type { CurveKind } from '../generated';
import { useClient, useCoreSlice } from '../core/react';
import { strings } from '../strings';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { useEffect, useRef, useState } from 'react';
import { useCompact } from './layoutLogic';
import { EdgeTools } from './EdgeTools';
import { toolsOf } from './toolPlan';
import { centreName } from './zipLogic';
import type { RefLineKey } from '../generated';
import { barState, ChipHold, linesSignature, rememberReference, traceOffer, TRACE_GRACE_MS, type BarState } from './linesLogic';

const KINDS: readonly CurveKind[] = ['spline', 'geodesic'];

/** The bar itself, without the core: what it shows for `state` and what its buttons ask for. */
export function LinesBarView({
  state,
  onKind,
  onDelete,
  locked = false,
}: {
  state: BarState;
  onKind: (kind: CurveKind) => void;
  onDelete: () => void;
  /** A pointer gesture is open: the buttons stay in place but do nothing. */
  locked?: boolean;
}) {
  return (
    <div className="lines-bar" data-testid="lines-bar" role="toolbar" aria-label={strings.lineKind}>
      {state.type === 'curve' && (
        <>
          <div className="group joined" data-testid="ctx-kind" role="group" aria-label={strings.lineKind}>
            {KINDS.map((k) => (
              <button
                key={k}
                className="seg"
                data-testid={`ctx-kind-${k}`}
                aria-pressed={state.kind === k}
                disabled={locked}
                onClick={() => {
                  if (state.kind !== k) onKind(k);
                }}
              >
                {strings.curveKind[k]}
              </button>
            ))}
          </div>
          <span className="lines-length" data-testid="ctx-length" title={strings.lineLength}>
            {state.length}
          </span>
          {state.hem !== null && (
            <span className="lines-hem" data-testid="ctx-hem" title={state.hem.title}>
              {state.hem.short}
            </span>
          )}
          {state.inner !== null && (
            <span className="lines-hem" data-testid="ctx-inner-cut" title={state.inner.title}>
              {state.inner.short}
            </span>
          )}
        </>
      )}
      <button data-testid="ctx-delete" className="danger" disabled={locked} onClick={onDelete}>
        {state.type === 'curve' ? strings.deleteLine : strings.deleteNode}
      </button>
    </div>
  );
}

/**
 * Contextual bar of the Linee mode: visible with a selection, and over it the switch "Cerniera" when the
 * line, or the centre tapped, is a seam. The `ctx-kind` testid is on the
 * group of the two kind buttons (`ctx-kind-spline`, `ctx-kind-geodesic`). Every action is a
 * command with a fresh gesture id, so it is one undo step.
 */
export function LinesBar() {
  const client = useClient();
  const interaction = useCoreSlice('interaction');
  const lines = useCoreSlice('lines');
  const locked = useGestureLocked();
  const state = barState(interaction, lines);
  const sel = interaction?.selection ?? null;
  const centre = centreName(sel, interaction?.mode);
  if (sel === null || (state === null && centre === null)) return null;
  return (
    <div className="lines-dock">
      {centre !== null && (
        <span className="lines-centre" data-testid="ctx-centre">
          {centre}
        </span>
      )}
      <EdgeTools place="lines" />
      {state !== null && (
        <LinesBarView
          state={state}
          locked={locked}
          onKind={(kind) => {
            if (clientGestureLocked(client)) return;
            if (sel.type === 'curve') {
              client.dispatch({ type: 'edit', edit: { type: 'setCurveKind', id: sel.id, kind }, gesture: client.beginGesture() });
            }
          }}
          onDelete={() => !clientGestureLocked(client) && client.dispatch({ type: 'deleteSelection', gesture: client.beginGesture() })}
        />
      )}
    </div>
  );
}

/** The switch of the mirror and one line that says what it does now: the view, without the core. */
export function MirrorSwitchView({ on, locked, onToggle }: { on: boolean; locked: boolean; onToggle: () => void }) {
  return (
    <div className="mirror-card" data-testid="mirror-card">
      <button
        type="button"
        role="switch"
        className="switch mirror-switch"
        data-testid="mirror-switch"
        aria-checked={on}
        disabled={locked}
        onClick={onToggle}
      >
        <span className="switch-track" aria-hidden="true">
          <span className="switch-thumb" />
        </span>
        <span>{strings.mirror}</span>
      </button>
      <p className="mirror-help" data-testid="mirror-help">
        {on ? strings.mirrorOn : strings.mirrorOff}
      </p>
    </div>
  );
}

/**
 * "Specchio" in the Linee mode, always in view (not with the selection): it draws half a garment and
 * the other half follows. One tap is one `setSymmetry` and one step of Annulla; a refusal of the core
 * (`rightSide`: lines on the right half) comes as a notice that says what to do, and the switch stays off.
 */
export function MirrorSwitch() {
  const client = useClient();
  const mode = useCoreSlice('interaction')?.mode;
  const lines = useCoreSlice('lines');
  const locked = useGestureLocked();
  if (mode !== 'lines' || lines === null) return null;
  return (
    <MirrorSwitchView
      on={lines.symmetry}
      locked={locked}
      onToggle={() => {
        if (clientGestureLocked(client)) return;
        client.dispatch({ type: 'edit', edit: { type: 'setSymmetry', on: !lines.symmetry }, gesture: client.beginGesture() });
      }}
    />
  );
}

/** The chip itself: what it says and what it asks for. */
export function TraceChipView({ line, locked, onTrace, onHold }: { line: RefLineKey; locked: boolean; onTrace: () => void; onHold: (held: boolean) => void }) {
  return (
    <button
      type="button"
      className="trace-chip"
      data-testid="trace-chip"
      disabled={locked}
      onClick={onTrace}
      onPointerEnter={() => onHold(true)}
      onPointerLeave={() => onHold(false)}
    >
      {strings.trace[line]}
    </button>
  );
}

/**
 * "Ricalca" in the Linee mode: appears when the core says a reference is under the pointer (mouse, pen in
 * range) or names it as the snap of a finger or a pen that touches; it stays a few seconds after the pointer
 * leaves, so that it can be reached. One tap is one `traceReference` (one step of Annulla); a refusal
 * (`overlapsLine`) comes as a notice by the toasts.
 */
export function TraceChip() {
  const client = useClient();
  const interaction = useCoreSlice('interaction');
  const locked = useGestureLocked();
  const lines = useCoreSlice('lines');
  const [remembered, setRemembered] = useState<RefLineKey | null>(null);
  const hold = useRef(new ChipHold());
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const forget = () => {
    hold.current.forget();
    if (timer.current !== null) clearTimeout(timer.current);
    timer.current = null;
    setRemembered(null);
  };
  useEffect(() => {
    const next = rememberReference(interaction, remembered);
    if (next !== remembered) setRemembered(next);
    const live = interaction?.referenceUnderPointer != null || interaction?.snap?.type === 'refLine';
    if (timer.current !== null) clearTimeout(timer.current);
    timer.current = null;
    if (next !== null && !live && !hold.current.held) timer.current = setTimeout(forget, TRACE_GRACE_MS);
  }, [interaction]); // eslint-disable-line react-hooks/exhaustive-deps
  // A gesture that traced a line, even one ending on a reference, leaves no chip behind.
  const signature = linesSignature(lines);
  const lastSignature = useRef(signature);
  useEffect(() => {
    if (lastSignature.current !== signature) forget();
    lastSignature.current = signature;
  }, [signature]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => () => {
    if (timer.current !== null) clearTimeout(timer.current);
  }, []);
  const line = traceOffer(interaction, remembered);
  const compact = useCompact();
  const pattern = useCoreSlice('pattern');
  // On a phone the place is that of the switches "Cerniera" and "Tasca" of the seam selected, or "Cinturino" and
  // "Paramontura" of a border, the choice of a neckline, "Polsino" of a sleeve, or "Volant" of any.
  const chosen = interaction?.selection ?? null;
  if (line === null || (compact && toolsOf(pattern, interaction, 'lines', false).length > 0)) return null;
  return (
    <TraceChipView
      line={line}
      locked={locked}
      onHold={(h) => {
        hold.current.held = h;
        if (h && timer.current !== null) {
          clearTimeout(timer.current);
          timer.current = null;
        } else if (!h) timer.current = setTimeout(forget, TRACE_GRACE_MS);
      }}
      onTrace={() => {
        if (clientGestureLocked(client)) return;
        client.dispatch({ type: 'traceReference', line });
        forget();
      }}
    />
  );
}
