import type { InputHub } from '../input/pointer';
import type { ViewPreset } from '../generated';
import { useDispatch } from '../core/react';
import { strings } from '../strings';
import { useCompact } from './layoutLogic';
import { RotateStrip } from './RotateStrip';

const VIEWS: readonly ViewPreset[] = ['front', 'back', 'left', 'right'];

export function ViewButtons({ views = VIEWS, onPick }: { views?: readonly ViewPreset[]; onPick?: () => void }) {
  const dispatch = useDispatch();
  return (
    <>
      {views.map((v) => (
        <button
          key={v}
          className="quiet"
          data-testid={`view-${v}`}
          title={strings.viewTitle[v]}
          onClick={() => {
            dispatch({ type: 'cameraView', view: v });
            onPick?.();
          }}
        >
          {strings.view[v]}
        </button>
      ))}
    </>
  );
}

/**
 * Under the body, everything that turns it: front and back, the tape to turn it by hand, the two sides.
 * On a phone only the tape: the views are in "Altro".
 */
export function ViewDock({ hub }: { hub: InputHub }) {
  const compact = useCompact();
  return (
    <div className="view-dock" role="group" aria-label={strings.views}>
      {compact ? null : <ViewButtons views={VIEWS.slice(0, 2)} />}
      <RotateStrip hub={hub} />
      {compact ? null : <ViewButtons views={VIEWS.slice(2)} />}
    </div>
  );
}
