import { useEffect } from 'react';
import { useCoreSlice } from '../core/react';
import { cursorFor } from './linesLogic';

/** Sets the cursor of the canvas from `interaction.hover` (the input hub never touches it). */
export function CanvasCursor({ canvas }: { canvas: HTMLCanvasElement }) {
  const interaction = useCoreSlice('interaction');
  const cursor = cursorFor(interaction?.mode ?? 'body', interaction?.hover ?? 'none', {
    gestureActive: interaction?.gestureActive,
    pullingCloth: interaction?.pullingCloth,
    moves: interaction?.hoverMoves,
  });
  useEffect(() => {
    canvas.style.cursor = cursor;
    return () => {
      canvas.style.cursor = '';
    };
  }, [canvas, cursor]);
  return null;
}
