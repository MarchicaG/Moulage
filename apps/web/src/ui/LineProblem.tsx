import type { LineWarning } from './piecesLogic';

/**
 * One line of warning for each defective curve: what is wrong and what to do. Each row is a
 * button that selects the curve (`onSelect`), so the user finds it on the body; the selected one is marked.
 */
export function LineProblem({
  warnings,
  selectedId = null,
  locked = false,
  onSelect,
}: {
  warnings: readonly LineWarning[];
  selectedId?: number | null;
  locked?: boolean;
  onSelect?: (id: number) => void;
}) {
  if (warnings.length === 0) return null;
  return (
    <div data-testid="line-problems">
      {warnings.map((w) => (
        <button
          key={w.id}
          type="button"
          className={`warn piece-warn line-problem${selectedId === w.id ? ' selected' : ''}`}
          data-testid="line-problem"
          data-problem={w.problem}
          aria-pressed={selectedId === w.id}
          disabled={locked}
          onClick={() => onSelect?.(w.id)}
        >
          <span aria-hidden="true">{'\u26a0'}</span> {w.text}
        </button>
      ))}
    </div>
  );
}
