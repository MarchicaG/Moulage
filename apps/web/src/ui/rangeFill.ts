import type { CSSProperties } from 'react';

/** How far a slider is filled, for the line of its track (`--v` in styles.css): the thumb is drawn by the browser. */
export function rangeFill(value: number, min: number, max: number): CSSProperties {
  const share = max > min ? Math.min(1, Math.max(0, (value - min) / (max - min))) : 0;
  return { '--v': `${Math.round(share * 1000) / 10}%` } as CSSProperties;
}
