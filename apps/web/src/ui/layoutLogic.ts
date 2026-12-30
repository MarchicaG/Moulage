import { useEffect, useState } from 'react';

/** Below this width (px) the interface is the one of a phone held upright. */
export const COMPACT_BELOW_PX = 600;
/** The same threshold as a media query (the width is a whole number of CSS px or a fraction of one). */
export const COMPACT_QUERY = `(max-width: ${COMPACT_BELOW_PX - 0.02}px)`;

/** `true` when a window `widthPx` wide gets the compact layout: tabs, one-row bars, sheets. */
export function isCompactWidth(widthPx: number): boolean {
  return widthPx < COMPACT_BELOW_PX;
}

/** The two tabs of the Cartamodello mode in the compact layout. */
export type PaneTab = 'body' | 'table';

/** `true` in the compact layout; follows the window. */
export function useCompact(): boolean {
  const [compact, setCompact] = useState(() => (typeof matchMedia === 'function' ? matchMedia(COMPACT_QUERY).matches : false));
  useEffect(() => {
    if (typeof matchMedia !== 'function') return;
    const q = matchMedia(COMPACT_QUERY);
    const on = () => setCompact(q.matches);
    on();
    q.addEventListener('change', on);
    return () => q.removeEventListener('change', on);
  }, []);
  return compact;
}
