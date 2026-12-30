import { useCoreSlice } from '../core/react';
import { strings } from '../strings';
import { snapLabel } from './linesLogic';
import { zipLength } from './zipLogic';

/**
 * Names what the pointer would snap to, at the top of the viewport (only in Linee), and says the length
 * of the zip while its slider is dragged on the body, where the finger does not cover it.
 */
export function SnapChip() {
  const interaction = useCoreSlice('interaction');
  const label = interaction?.mode === 'lines' ? snapLabel(interaction.snap) : null;
  const closure = interaction?.closure;
  if (interaction?.gestureActive === true && interaction.hover === 'slider' && closure?.on === true) {
    return (
      <div className="snap-chip zip-drag" data-testid="zip-drag" role="status">
        {strings.zip.name} {zipLength(closure)}
      </div>
    );
  }
  if (label === null) return null;
  return (
    <div className="snap-chip" data-testid="snap-chip" role="status" aria-label={strings.snapTo}>
      {label}
    </div>
  );
}
