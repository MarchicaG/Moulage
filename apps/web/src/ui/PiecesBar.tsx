import type { CoreClient } from '../core/client';
import { useClient, useCoreSlice } from '../core/react';
import { strings } from '../strings';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { LineProblem } from './LineProblem';
import { PieceChips } from './PieceChips';
import { lineWarnings } from './piecesLogic';

/** One tap: the piece goes from cut once to a mirrored pair or back (`setPieceCopies`, one step of Annulla). */
export function toggleCopies(client: Pick<CoreClient, 'getState' | 'beginGesture' | 'dispatch'>, id: number): void {
  if (clientGestureLocked(client)) return;
  const current = client.getState()?.pieces.pieces.find((p) => p.id === id)?.copies;
  if (current === undefined) return;
  const gesture = client.beginGesture();
  client.dispatch({ type: 'edit', edit: { type: 'setPieceCopies', id, copies: current === 'one' ? 'mirroredPair' : 'one' }, gesture });
  client.dispatch({ type: 'endGesture', gesture });
}

/** "Tagliare 2, uno in specchio" for the selected piece: a switch, in the bar of the piece and over the table. */
export function CopiesSwitch({ pieceId, className = '', note = true }: { pieceId: number; className?: string; note?: boolean }) {
  const client = useClient();
  const pieces = useCoreSlice('pieces')?.pieces ?? [];
  const locked = useGestureLocked();
  const mirror = useCoreSlice('lines')?.symmetry ?? false;
  const piece = pieces.find((p) => p.id === pieceId);
  if (piece === undefined || piece.status.type !== 'ok') return null;
  // `note` off: an edge of it is selected, and this is about the piece.
  // With the Specchio on how a piece is cut is told by the core, not chosen: a note, not a switch.
  if (mirror) {
    const text = strings.cutNote[piece.cut];
    return text === '' || !note ? null : (
      <p className="cut-note" data-testid="cut-note" data-cut={piece.cut}>
        {text}
      </p>
    );
  }
  const on = piece.copies === 'mirroredPair';
  return (
    <button
      type="button"
      role="switch"
      className={`switch copies-switch ${className}`.trim()}
      data-testid="copies-switch"
      aria-checked={on}
      disabled={locked}
      onClick={() => toggleCopies(client, pieceId)}
    >
      <span className="switch-track" aria-hidden="true">
        <span className="switch-thumb" />
      </span>
      <span>{strings.table.copies}</span>
    </button>
  );
}

/** The Pezzi mode: the pieces with their names and states, the warnings of the lines, and "Elimina" for the selected piece. */
export function PiecesBar() {
  const client = useClient();
  const pieces = useCoreSlice('pieces')?.pieces ?? [];
  const lines = useCoreSlice('lines');
  const selection = useCoreSlice('interaction')?.selection ?? null;
  const locked = useGestureLocked();
  const selected = selection?.type === 'piece';
  const selectedPiece = selection?.type === 'piece' ? selection.id : null;
  const selectedCurve = selection?.type === 'curve' ? selection.id : null;

  return (
    <aside className="panel pieces-panel" data-testid="pieces-panel">
      <h1>{strings.piecesTitle}</h1>
      {pieces.length === 0 && (
        <p className="pieces-hint" data-testid="pieces-hint">
          {strings.piecesHint}
        </p>
      )}
      <PieceChips pieces={pieces} selection={selection} locked={locked} />
      {selectedPiece !== null && <CopiesSwitch pieceId={selectedPiece} />}
      {selected && (
        <button
          className="danger"
          data-testid="piece-delete"
          disabled={locked}
          onClick={() => !clientGestureLocked(client) && client.dispatch({ type: 'deleteSelection', gesture: client.beginGesture() })}
        >
          {strings.deletePiece}
        </button>
      )}
      <LineProblem
        warnings={lineWarnings(lines?.curves ?? [])}
        selectedId={selectedCurve}
        locked={locked}
        onSelect={(id) => !clientGestureLocked(client) && client.dispatch({ type: 'selectCurve', id })}
      />
    </aside>
  );
}
