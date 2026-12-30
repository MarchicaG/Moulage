import { useMemo } from 'react';
import { useClient, useCoreSlice } from '../core/react';
import { language } from '../i18n';
import { BandGesture } from './bandLogic';
import { BandRowView } from './BandRow';
import { cuffState } from './collarLogic';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { withLoss } from './lossLogic';
import { useToolShown } from './toolContext';

/**
 * "Polsino" for the end of the sleeve selected, on the body or on the table: one tap puts it, one takes it away, a drag
 * of the slider is its height; each is one step of Annulla, and at its end the line goes up the arm by the height. Nothing while the core names no such end.
 */
export function CuffRow() {
  const client = useClient();
  const pattern = useCoreSlice('pattern');
  const interaction = useCoreSlice('interaction');
  const selection = interaction?.selection ?? null;
  const chip = interaction?.cuff;
  const locked = useGestureLocked();
  const gesture = useMemo(() => new BandGesture(() => client.beginGesture(), (c) => client.dispatch(c), 'setCuff'), [client]);
  const end = useMemo(() => () => gesture.close(), [gesture]);
  const state = useMemo(() => cuffState(pattern, selection, chip), [pattern, selection, chip, language]);
  const shown = useToolShown('cuff');
  if (state === null || !shown) return null;
  return (
    <BandRowView
      kind="cuff"
      state={withLoss(state, interaction?.losses?.cuff)}
      locked={locked}
      onToggle={() => {
        if (clientGestureLocked(client)) return;
        gesture.close();
        gesture.change(state.curve, state.on ? null : state.heightMm);
        gesture.close();
      }}
      onHeight={(mm) => {
        if (!clientGestureLocked(client)) gesture.change(state.curve, mm);
      }}
      onEnd={end}
    />
  );
}
