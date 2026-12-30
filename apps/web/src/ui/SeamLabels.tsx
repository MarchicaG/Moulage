import { memo } from 'react';
import type { SeamLabel } from './patternLogic';

/**
 * The letters of the seams, on the table: the same letter on the two edges that are sewn together,
 * inside the piece beside the contour. The text keeps its size when the table is zoomed
 * (`scale` is the zoom), so the labels are laid out again per view, never per frame of the core.
 * An off seam is written in amber with its difference in mm. `lying`: the table is on its side, the
 * letters stay upright.
 */
export const SeamLabels = memo(function SeamLabels({ labels, scale, lying = false }: { labels: readonly SeamLabel[]; scale: number; lying?: boolean }) {
  return (
    <g className="pt-seam-labels" pointerEvents="none" aria-hidden="true">
      {labels.map((l) => (
        <text
          key={l.key}
          className="pt-letter"
          data-off={l.off}
          data-gathered={l.gathered}
          data-testid={`seam-label-${l.key}`}
          transform={`translate(${l.x} ${l.y}) scale(${1 / scale})${lying ? ` translate(${l.dx} ${l.dy}) rotate(90)` : ''}`}
          x={lying ? 0 : l.dx}
          y={lying ? 0 : l.dy}
          textAnchor={lying ? 'middle' : l.anchor}
          fontSize={l.size}
        >
          {l.text}
        </text>
      ))}
    </g>
  );
});
