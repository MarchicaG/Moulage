import { useRef, useState } from 'react';
import type { PieceView, SelectionView } from '../generated';
import type { CoreClient } from '../core/client';
import { useClient } from '../core/react';
import { strings } from '../strings';
import { clientGestureLocked } from './gestureLock';
import { areaText, cssColor, defaultPieceName, nameToSend, shownName, statusText } from './piecesLogic';

/** Touching a chip selects its piece in the core, as a tap on the body does; not during a gesture. */
export function selectChip(client: Pick<CoreClient, 'dispatch' | 'getState'>, id: number, selected: boolean): void {
  if (selected || clientGestureLocked(client)) return;
  client.dispatch({ type: 'selectPiece', id });
}

/**
 * One piece: a color swatch, a name that can be written in place, its area or what to do about it.
 * The field shows the name in the current language and sends one only when it is typed over.
 * Typing sends `setPieceName` in one gesture; Enter or leaving the field closes it (one undo step).
 */
export function PieceChip({
  piece,
  pieces,
  selected,
  locked,
}: {
  piece: PieceView;
  pieces: readonly PieceView[];
  selected: boolean;
  locked: boolean;
}) {
  const client = useClient();
  const gesture = useRef<number | null>(null);
  // The name when the typing began, to come back to it as it was stored.
  const start = useRef({ name: '', shown: '' });
  const [local, setLocal] = useState<string | null>(null);
  const status = statusText(piece.status, pieces);
  const area = piece.status.type === 'ok' ? areaText(piece.areaMm2) : '';

  const end = () => {
    if (gesture.current !== null) client.dispatch({ type: 'endGesture', gesture: gesture.current });
    gesture.current = null;
    setLocal(null);
  };

  return (
    <li
      className="piece-chip"
      data-testid={`piece-${piece.id}`}
      data-status={piece.status.type}
      aria-current={selected ? 'true' : undefined}
      data-selected={selected}
      onClick={() => selectChip(client, piece.id, selected)}
    >
      <span className="piece-swatch" style={{ background: cssColor(piece.color) }} aria-hidden="true" />
      <div className="piece-body">
        <input
          className="piece-name"
          data-testid={`piece-${piece.id}-name`}
          aria-label={strings.pieceName}
          disabled={locked}
          value={local ?? shownName(piece)}
          placeholder={defaultPieceName(pieces, piece.id)}
          onChange={(e) => {
            if (clientGestureLocked(client)) return;
            if (gesture.current === null) {
              gesture.current = client.beginGesture();
              start.current = { name: piece.name, shown: shownName(piece) };
            }
            setLocal(e.target.value);
            client.dispatch({ type: 'edit', edit: { type: 'setPieceName', id: piece.id, name: nameToSend(e.target.value, start.current) }, gesture: gesture.current });
          }}
          onBlur={end}
          onKeyDown={(e) => {
            if (e.key === 'Enter') e.currentTarget.blur();
          }}
        />
        {area !== '' && (
          <span className="piece-area" data-testid={`piece-${piece.id}-area`}>
            {area}
          </span>
        )}
        {status !== '' && (
          <p className="warn piece-status" data-testid={`piece-${piece.id}-status`}>
            {status}
          </p>
        )}
      </div>
    </li>
  );
}

/** The pieces of the document, in the order of the core. */
export function PieceChips({
  pieces,
  selection,
  locked,
}: {
  pieces: readonly PieceView[];
  selection: SelectionView | null;
  locked: boolean;
}) {
  return (
    <ul className="piece-chips" data-testid="pieces-list" aria-label={strings.piecesTitle}>
      {pieces.map((p) => (
        <PieceChip key={p.id} piece={p} pieces={pieces} locked={locked} selected={selection?.type === 'piece' && selection.id === p.id} />
      ))}
    </ul>
  );
}
