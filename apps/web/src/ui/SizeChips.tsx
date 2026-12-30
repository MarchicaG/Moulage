import { useClient, useCoreSlice } from '../core/react';
import { strings } from '../strings';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { sizeMark, sizeSentence, sizesSummary, sizesWorthShowing } from './readyLogic';
import { useSizeCheck } from './useSizeCheck';

/**
 * The sizes of the table as chips; one tap applies the size (one undo step). A dot on a chip says
 * the garment does not hold at that size (amber: a warning, red: it cannot be printed), a quiet pulse
 * that the check is still coming; the same is said in words under the chips and to a screen reader.
 */
export function SizeChips() {
  const avatar = useCoreSlice('avatar');
  const pieceCount = useCoreSlice('pieces')?.pieces.length ?? 0;
  const checks = sizesWorthShowing(useCoreSlice('sizes'), pieceCount);
  const client = useClient();
  const locked = useGestureLocked();
  useSizeCheck(true);
  const sizes = avatar?.sizes ?? [];
  if (sizes.length === 0) return null;
  const summary = sizesSummary(checks);
  return (
    <>
      <div className="size-chips segments" role="group" aria-label={strings.sizes} data-testid="sizes">
        {sizes.map((n) => {
          const mark = sizeMark(checks, n);
          const said = sizeSentence(checks, n);
          return (
            <span key={n} className="size-chip">
              <button
                className="chip"
                data-testid={`size-${n}`}
                data-mark={mark}
                aria-pressed={avatar?.size === n}
                aria-describedby={said === '' ? undefined : `size-note-${n}`}
                disabled={locked}
                onClick={() => !clientGestureLocked(client) && client.dispatch({ type: 'applySize', size: n, gesture: client.beginGesture() })}
              >
                {n}
                {(mark === 'warn' || mark === 'blocked' || mark === 'wait') && <i className="size-dot" aria-hidden="true" />}
              </button>
              {said !== '' && (
                <span id={`size-note-${n}`} className="sr-only">
                  {said}
                </span>
              )}
            </span>
          );
        })}
      </div>
      {summary !== '' && (
        <p className="size-summary" data-testid="sizes-summary" role="status">
          {summary}
        </p>
      )}
    </>
  );
}
