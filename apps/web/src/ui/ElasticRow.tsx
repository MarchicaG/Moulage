import { useMemo } from 'react';
import { useClient, useCoreSlice } from '../core/react';
import { language } from '../i18n';
import { BandGesture } from './bandLogic';
import { BandRowView } from './BandRow';
import { elasticState } from './elasticLogic';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { withLoss, withOffLoss } from './lossLogic';
import { useToolShown } from './toolContext';
import { wearNow } from './wornLogic';

/**
 * "Elastico" for the waist, the end of the sleeve or of the leg selected, on the body or on the table: one tap puts it
 * and takes off what else opened the border, one takes it away, a drag of the slider is its width; each is one step of
 * Annulla. The garment goes on the body with it: the gathers are what the tap is for.
 */
export function ElasticRow() {
  const client = useClient();
  const pattern = useCoreSlice('pattern');
  const interaction = useCoreSlice('interaction');
  const selection = interaction?.selection ?? null;
  const chip = interaction?.elastic;
  const locked = useGestureLocked();
  const gesture = useMemo(() => new BandGesture(() => client.beginGesture(), (c) => client.dispatch(c), 'setElastic'), [client]);
  const end = useMemo(() => () => gesture.close(), [gesture]);
  const state = useMemo(() => elasticState(pattern, selection, chip), [pattern, selection, chip, language]);
  const shown = useToolShown('elastic');
  if (state === null || !shown) return null;
  return (
    <BandRowView
      kind="elastic"
      state={withOffLoss(withLoss(state, interaction?.losses?.elastic), interaction?.losses?.elastic)}
      locked={locked}
      onToggle={() => {
        if (clientGestureLocked(client)) return;
        gesture.close();
        gesture.change(state.curve, state.on ? null : state.heightMm);
        gesture.close();
        if (!state.on) wearNow(client);
      }}
      onHeight={(mm) => {
        if (!clientGestureLocked(client)) gesture.change(state.curve, mm);
      }}
      onEnd={end}
    />
  );
}
