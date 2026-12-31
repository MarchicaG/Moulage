import { useId, useMemo } from 'react';
import { useClient, useCoreSlice } from '../core/react';
import { language } from '../i18n';
import { strings } from '../strings';
import { bandState } from './bandLogic';
import { collarState } from './collarLogic';
import { elasticOn } from './elasticLogic';
import { facingState, facingTap, inOneStep, type FacingState } from './facingLogic';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { withLoss } from './lossLogic';
import { ToolHelp, useToolShown } from './toolContext';

/** The switch "Paramontura" and one sentence: the view, without the core. */
export function FacingRowView({ state, locked, onToggle, className = '' }: { state: FacingState; locked: boolean; onToggle: () => void; className?: string }) {
  const help = useId();
  return (
    <div className={`zip-row facing-row ${className}`.trim()} data-testid="facing-row" data-tool="facing">
      <button type="button" role="switch" className="switch zip-switch" data-testid="facing-switch" aria-describedby={help} aria-checked={state.on} disabled={locked} onClick={onToggle}>
        <span className="switch-track" aria-hidden="true">
          <span className="switch-thumb" />
        </span>
        <span>{strings.facing.name}</span>
      </button>
      <ToolHelp kinds={['facing']} id={help} tone={state.tone} testid="facing-help">
        {state.help}
      </ToolHelp>
    </div>
  );
}

/**
 * "Paramontura" for the border selected, on the body or on the table: one tap puts it, one takes it away. Where the
 * core offers a collar it is one of the three of `CollarRow`, and not a switch of its own.
 */
export function FacingRow({ className }: { className?: string }) {
  const client = useClient();
  const pattern = useCoreSlice('pattern');
  const interaction = useCoreSlice('interaction');
  const selection = interaction?.selection ?? null;
  const locked = useGestureLocked();
  const state = useMemo(() => facingState(pattern, selection), [pattern, selection, language]);
  const shown = useToolShown('facing');
  if (state === null || !shown || collarState(pattern, selection) !== null) return null;
  return (
    <FacingRowView
      // That it takes the place of the waistband or of the elastic is in its own sentence.
      state={withLoss(state, interaction?.losses?.facing, 'band', 'elastic')}
      locked={locked}
      className={className}
      onToggle={() => {
        if (clientGestureLocked(client)) return;
        const band = bandState(pattern, selection);
        inOneStep(() => client.beginGesture(), (c) => client.dispatch(c), facingTap(state, band?.on === true ? band.curve : null), state.on ? null : elasticOn(pattern, state.curve));
      }}
    />
  );
}
