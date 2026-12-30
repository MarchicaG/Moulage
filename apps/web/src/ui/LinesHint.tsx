import { useEffect, useState } from 'react';
import { useCoreSlice } from '../core/react';
import { strings } from '../strings';
import { ExampleButtons } from './ExampleButtons';
import { documentEmpty, showExamplesHint } from './examplesLogic';
import { showPills } from './guideLogic';
import { guideStore, useGuideState } from './guideStore';
import { showHint, showMoveHint } from './linesLogic';

/**
 * One line of help. With lines and none selected, in Linee, how one is moved. While the document is empty: in Linee how to draw, and everywhere but beside
 * the table the examples to start from. At the very first start, three choices instead (M5-T02);
 * with the guide open its strip says what to do and this hint stays out of the way.
 */
export function LinesHint() {
  const interaction = useCoreSlice('interaction');
  const mode = interaction?.mode ?? 'body';
  const lines = useCoreSlice('lines');
  const pieces = useCoreSlice('pieces');
  const guide = useGuideState();
  const label = useCoreSlice('history')?.undoLabel?.type;
  // Whoever has moved a line knows how: the hint does not come back.
  const [moved, setMoved] = useState(false);
  useEffect(() => {
    if (label === 'moveNode' || label === 'bendLine') setMoved(true);
  }, [label]);
  const draw = showHint(mode, lines) && !guide.open;
  const move = showMoveHint(interaction, lines, moved) && !guide.open;
  const pills = lines !== null && showPills({ empty: documentEmpty(lines, pieces), chosen: guide.chosen, hadWork: guide.hadWork, mode });
  const examples = showExamplesHint(mode, lines, pieces) && !pills && !guide.open && !guide.quiet;
  if (!draw && !move && !examples && !pills) return null;
  return (
    <div className="lines-hint" data-corner={!draw && (pills || examples)} data-testid="start-hint">
      {pills && <p className="start-title">{strings.guide.pillsLabel}</p>}
      {pills && (
        <div className="guide-pills" role="group" aria-label={strings.guide.pillsLabel} data-testid="guide-pills">
          <button type="button" className="primary" data-testid="guide-start" onClick={() => guideStore().open()}>
            {strings.guide.skirt}
          </button>
          <button type="button" data-testid="guide-examples" onClick={() => guideStore().chooseExamples()}>
            {strings.guide.example}
          </button>
          <button type="button" data-testid="guide-alone" onClick={() => guideStore().chooseAlone()}>
            {strings.guide.alone}
          </button>
        </div>
      )}
      {draw && <p data-testid="hint">{strings.lineHint}</p>}
      {move && <p data-testid="move-hint">{strings.moveHint}</p>}
      {examples && (
        <p className="examples-hint" data-testid="examples-hint">
          <span className="examples-hint-label">{draw ? strings.examplesOr : strings.examplesStart}</span> <ExampleButtons />
        </p>
      )}
    </div>
  );
}
