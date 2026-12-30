import { useId } from 'react';
import { useClient, useCoreSlice } from '../core/react';
import { strings } from '../strings';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { withLoss } from './lossLogic';
import { pocketState, type PocketState } from './pocketLogic';
import { ToolHelp, useToolShown } from './toolContext';

/** The switch "Tasca" and one sentence: the view, without the core. */
export function PocketRowView({ state, locked, onToggle, className = '' }: { state: PocketState; locked: boolean; onToggle: () => void; className?: string }) {
  const help = useId();
  return (
    <div className={`zip-row pocket-row ${className}`.trim()} data-testid="pocket-row" data-tool="pocket">
      <button type="button" role="switch" className="switch zip-switch" data-testid="pocket-switch" aria-checked={state.on} aria-describedby={help} aria-disabled={state.disabled || undefined} disabled={locked} onClick={state.disabled ? undefined : onToggle}>
        <span className="switch-track" aria-hidden="true">
          <span className="switch-thumb" />
        </span>
        <span>{strings.pocket.name}</span>
      </button>
      <ToolHelp kinds={['pocket']} id={help} tone={state.tone} testid="pocket-help">
        {state.help}
      </ToolHelp>
    </div>
  );
}

/** "Tasca" for the side seam selected, on the body or on the table: one tap puts it, one takes it away. */
export function PocketRow({ className }: { className?: string }) {
  const client = useClient();
  const interaction = useCoreSlice('interaction');
  const pattern = useCoreSlice('pattern');
  const locked = useGestureLocked();
  const own = pocketState(interaction?.pocket, pattern);
  const shown = useToolShown('pocket');
  if (own === null || !shown) return null;
  const state = withLoss(own, interaction?.losses?.pocket);
  return (
    <PocketRowView
      state={state}
      locked={locked}
      className={className}
      onToggle={() => {
        if (!clientGestureLocked(client)) client.dispatch({ type: 'setPocket', curve: state.curve, on: !state.on, gesture: client.beginGesture() });
      }}
    />
  );
}
