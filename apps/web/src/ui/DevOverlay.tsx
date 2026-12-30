import { useEffect, useState } from 'react';
import { useCoreSlice, useDispatch } from '../core/react';
import type { SelectionView } from '../generated';
import { strings } from '../strings';

/** The selection in a few characters, for the dev line. */
function selectionText(selection: SelectionView): string {
  if (selection.type === 'centre') return `centre ${selection.curve}`;
  return selection.type === 'edge' ? `edge ${selection.piece}/${selection.curve}` : `${selection.type} ${selection.id}`;
}

/** `?dev=1` shows the switch of the timings overlay; the P key works always. */
export function isDevMode(): boolean {
  return new URLSearchParams(window.location.search).get('dev') === '1';
}

/**
 * Developer tool over the viewport: the timings of the frame and, in dev mode, the interaction
 * state. The switch stays in the DOM (`perf-toggle`) but is only visible with `?dev=1`.
 */
export function DevOverlay() {
  const perf = useCoreSlice('perf');
  const interaction = useCoreSlice('interaction');
  const dispatch = useDispatch();
  const dev = isDevMode();
  const enabled = perf?.enabled ?? false;
  // The box answers the click at once; the core's answer (or the P key) takes over when it arrives.
  const [checked, setChecked] = useState(enabled);
  useEffect(() => setChecked(enabled), [enabled]);

  return (
    <div className="dev-overlay">
      <label className="dev-toggle" hidden={!dev}>
        <input
          data-testid="perf-toggle"
          type="checkbox"
          checked={checked}
          onChange={(e) => {
            setChecked(e.target.checked);
            dispatch({ type: 'setPerfOverlay', enabled: e.target.checked });
          }}
        />
        {strings.perfOverlay}
      </label>
      {enabled && perf !== null && (
        <dl className="perf" data-testid="perf">
          <dt>{strings.frameCpu}</dt>
          <dd>{perf.frameCpuMs.toFixed(2)} ms</dd>
          {perf.passes.map((p) => (
            <div key={p.label} className="perf-pass">
              <dt>{p.label}</dt>
              <dd>{p.gpuMs.toFixed(3)} ms</dd>
            </div>
          ))}
          {perf.passes.length === 0 && <dd>{strings.noGpuTimers}</dd>}
        </dl>
      )}
      {(dev || enabled) && interaction !== null && (
        <p className="perf" data-testid="dev-interaction">
          {strings.devInteraction}: {interaction.mode} · {interaction.hover} · {interaction.gestureActive ? 'gesture' : 'idle'}
          {interaction.selection !== null ? ` · ${selectionText(interaction.selection)}` : ''}
        </p>
      )}
    </div>
  );
}
