import { useEffect, useRef } from 'react';
import type { InputHub } from '../input/pointer';
import { strings } from '../strings';

/**
 * The "ruota" strip at the bottom of the viewport: a horizontal drag orbits sideways. Always
 * available, so a finger or a pen can turn the body without leaving the tool (D26). It has no
 * state in the core: a cancelled drag has nothing to revert.
 */
export function RotateStrip({ hub }: { hub: InputHub }) {
  const active = useRef<{ id: number; x: number } | null>(null);

  useEffect(() => {
    const end = () => {
      active.current = null;
    };
    // Blur and a hidden page end the drag, like on the canvas.
    const onVisibility = () => {
      if (document.visibilityState === 'hidden') end();
    };
    window.addEventListener('blur', end);
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      window.removeEventListener('blur', end);
      document.removeEventListener('visibilitychange', onVisibility);
    };
  }, []);

  return (
    <div
      className="rotate-strip"
      data-testid="rotate-strip"
      role="img"
      aria-label={strings.rotateHint}
      title={strings.rotateHint}
      onContextMenu={(e) => e.preventDefault()}
      onPointerDown={(e) => {
        if (active.current !== null || (e.pointerType === 'mouse' && e.button !== 0)) return;
        try {
          e.currentTarget.setPointerCapture(e.pointerId);
        } catch {
          // already gone: the move events stop and the drag ends with the next down
        }
        e.preventDefault();
        active.current = { id: e.pointerId, x: e.clientX };
      }}
      onPointerMove={(e) => {
        const a = active.current;
        if (a?.id !== e.pointerId) return;
        hub.orbitStrip(e.clientX - a.x);
        a.x = e.clientX;
      }}
      onPointerUp={(e) => {
        if (active.current?.id === e.pointerId) active.current = null;
      }}
      onPointerCancel={(e) => {
        if (active.current?.id === e.pointerId) active.current = null;
      }}
      onLostPointerCapture={(e) => {
        if (active.current?.id === e.pointerId) active.current = null;
      }}
    >
      <span className="rotate-label">{strings.rotate}</span>
    </div>
  );
}
