import type { CoreClient } from '../core/client';
import { useClient, useCoreSlice } from '../core/react';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { strings } from '../strings';
import { offTheFold } from './patternLogic';

/** Sews the centres of `piece` that keep it off the fold: the core says which, in one step of Annulla. */
export function sewCentres(client: Pick<CoreClient, 'dispatch' | 'getState' | 'beginGesture'>, piece: number): void {
  if (clientGestureLocked(client)) return;
  client.dispatch({ type: 'sewCentres', piece, gesture: client.beginGesture() });
}

/**
 * «Cuci il centro», beside the sentence of a piece refused on the fold; nothing for any other piece.
 * `where` names it for the tests: the same button stands wherever the refusal is said.
 */
export function SewCentre({ piece, where }: { piece: number | null | undefined; where: 'ready' | 'table' | 'print' | 'worn' }) {
  const client = useClient();
  const locked = useGestureLocked();
  const pattern = useCoreSlice('pattern');
  if (piece == null || !offTheFold(pattern?.pieces.find((p) => p.id === piece))) return null;
  return (
    <button type="button" className="sew-centre" data-testid={`sew-centre-${where}`} disabled={locked} onClick={() => sewCentres(client, piece)}>
      {strings.table.sewCentre}
    </button>
  );
}
