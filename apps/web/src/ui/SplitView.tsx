import { useCallback, useEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from 'react';
import { useCompact, type PaneTab } from './layoutLogic';
import { strings } from '../strings';

const MIN = 0.2;
const MAX = 0.8;
/** Share of the body on a phone held upright, until the divider is moved. */
const PORTRAIT_BODY = 0.4;

/** Share of the space taken by the first pane for a pointer at `pos` inside `[start, start + size]`. */
export function splitFraction(pos: number, start: number, size: number): number {
  if (!(size > 0)) return 0.5;
  return Math.min(MAX, Math.max(MIN, (pos - start) / size));
}

/** `true` on a phone held upright: body above, table below. */
function usePortrait(): boolean {
  const [portrait, setPortrait] = useState(() => (typeof matchMedia === 'function' ? matchMedia('(max-width: 700px) and (orientation: portrait)').matches : false));
  useEffect(() => {
    const q = matchMedia('(max-width: 700px) and (orientation: portrait)');
    const on = () => setPortrait(q.matches);
    q.addEventListener('change', on);
    return () => q.removeEventListener('change', on);
  }, []);
  return portrait;
}

/**
 * Two panes with a draggable divider: side by side, or stacked on a phone held upright. With no
 * `second` the first pane fills the space (and stays mounted in the same place of the tree).
 *
 * Below 600 px of width the two panes are two full-height tabs, "Corpo" and "Tavolo": both stay
 * mounted, so the selection, the zoom of the table and the print preview are kept when passing
 * from one to the other (the hidden one is only not shown and takes no touch). `bodyAction` is drawn beside the
 * tabs while the body is shown: what the hidden table would offer; it gets the way to show the table.
 */
export function SplitView({ first, second, bodyAction }: { first: ReactNode; second: ReactNode | null; bodyAction?: (showTable: () => void) => ReactNode }) {
  const portrait = usePortrait();
  const compact = useCompact();
  const [tab, setTab] = useState<PaneTab>('table');
  const tabs = compact && second !== null;
  // Until the divider is moved: half and half side by side; on a phone held upright the table,
  // which has the pieces, the status line and the controls, takes more than the body.
  const [moved, setFraction] = useState<number | null>(null);
  const fraction = moved ?? (portrait ? PORTRAIT_BODY : 0.5);
  const box = useRef<HTMLDivElement>(null);
  const dragging = useRef(false);

  const dragTo = useCallback(
    (e: PointerEvent) => {
      const el = box.current;
      if (el === null) return;
      const r = el.getBoundingClientRect();
      setFraction(portrait ? splitFraction(e.clientY, r.top, r.height) : splitFraction(e.clientX, r.left, r.width));
    },
    [portrait],
  );
  const onKey = (e: KeyboardEvent) => {
    const back = portrait ? 'ArrowUp' : 'ArrowLeft';
    const forward = portrait ? 'ArrowDown' : 'ArrowRight';
    if (e.key === back) setFraction(Math.max(MIN, fraction - 0.05));
    else if (e.key === forward) setFraction(Math.min(MAX, fraction + 0.05));
  };

  const hide = (pane: PaneTab) => (tabs && tab !== pane ? { 'data-hidden': 'true', inert: true, 'aria-hidden': true } : {});
  return (
    <div className="split" data-split={second === null ? 'off' : tabs ? 'tabs' : portrait ? 'v' : 'h'}>
      {tabs ? (
        <div className="split-tabs" data-testid="split-tabs">
          <div role="tablist" aria-label={strings.table.tabs} className="split-tablist">
          {(['body', 'table'] as const).map((t) => (
            <button key={t} role="tab" className="seg" data-testid={`tab-${t}`} aria-selected={tab === t} onClick={() => setTab(t)}>
              {t === 'body' ? strings.table.tabBody : strings.table.tabTable}
            </button>
          ))}
          </div>
          {tab === 'body' ? bodyAction?.(() => setTab('table')) : null}
        </div>
      ) : null}
      <div ref={box} className="split-panes">
        <div className="split-first" style={second === null || tabs ? undefined : { flexBasis: `${fraction * 100}%` }} {...hide('body')}>
          {first}
        </div>
        {second !== null && !tabs && (
          <div
            className="split-divider"
            data-testid="split-divider"
            role="separator"
            aria-orientation={portrait ? 'horizontal' : 'vertical'}
            aria-label={strings.table.divider}
            tabIndex={0}
            onKeyDown={onKey}
            onPointerDown={(e) => {
              dragging.current = true;
              e.currentTarget.setPointerCapture(e.pointerId);
            }}
            onPointerMove={(e) => dragging.current && dragTo(e)}
            onPointerUp={(e) => {
              dragging.current = false;
              e.currentTarget.releasePointerCapture(e.pointerId);
            }}
            onPointerCancel={() => (dragging.current = false)}
          >
            <span className="split-grip" />
          </div>
        )}
        {second !== null && (
          <div className="split-second" {...hide('table')}>
            {second}
          </div>
        )}
      </div>
    </div>
  );
}
