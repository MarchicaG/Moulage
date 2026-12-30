import { useClient, useCoreSlice } from '../core/react';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { LineProblem } from './LineProblem';
import { lineWarnings } from './piecesLogic';

/** The Linee mode: the warnings of the defective lines, floating at a corner so nothing moves when they appear. */
export function LinesProblems() {
  const client = useClient();
  const interaction = useCoreSlice('interaction');
  const lines = useCoreSlice('lines');
  const locked = useGestureLocked();
  if (interaction?.mode !== 'lines') return null;
  const warnings = lineWarnings(lines?.curves ?? []);
  if (warnings.length === 0) return null;
  const sel = interaction.selection;
  return (
    <div className="lines-problems">
      <LineProblem
        warnings={warnings}
        selectedId={sel?.type === 'curve' ? sel.id : null}
        locked={locked}
        onSelect={(id) => !clientGestureLocked(client) && client.dispatch({ type: 'selectCurve', id })}
      />
    </div>
  );
}
