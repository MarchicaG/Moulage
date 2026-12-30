import { useMemo, useRef, useState } from 'react';
import { useClient, useCoreSlice } from '../core/react';
import { language } from '../i18n';
import { strings } from '../strings';
import { collarState, finishTap, zipTap, type CollarState, type NeckFinish } from './collarLogic';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { neckLoss } from './lossLogic';
import { ToolHelp } from './toolContext';

const nameOf = (finish: NeckFinish): string => (finish === 'bias' ? strings.collar.bias : strings[finish].name);

/**
 * The choice "Sbieco / Paramontura / Colletto" and one sentence: the view, without the core. A collar that cannot go
 * stays in its place, greyed; a tap on it says why.
 */
export function CollarRowView({
  state,
  locked,
  onChoose,
  onZip,
}: {
  state: CollarState;
  locked: boolean;
  onChoose: (finish: NeckFinish) => void;
  onZip: () => void;
}) {
  // Asked about this neckline as it is now: another line, or another finish, says its own sentence again.
  const now = `${state.curve} ${state.chosen}`;
  const group = useRef<HTMLDivElement>(null);
  const [asked, setAsked] = useState<string | null>(null);
  const why = asked === now ? state.refused : null;
  // What the other finishes take away may follow it.
  const refusing = state.refused !== null && (why ?? state.help).startsWith(state.refused);
  return (
    <div className="zip-row collar-row" data-testid="collar-row" data-tool="collar" data-chosen={state.chosen}>
      <div ref={group} className="group joined neck-choice" role="group" aria-label={strings.collar.group}>
        {state.options.map((finish) => {
          const off = finish === 'collar' && !state.can && state.chosen !== 'collar';
          return (
            <button
              key={finish}
              type="button"
              className="seg"
              data-testid={`finish-${finish}`}
              aria-pressed={state.chosen === finish}
              aria-disabled={off || undefined}
              disabled={locked}
              title={off ? (state.refused ?? undefined) : undefined}
              onClick={() => {
                if (off) setAsked(now);
                else if (state.chosen !== finish) onChoose(finish);
              }}
            >
              {nameOf(finish)}
            </button>
          );
        })}
      </div>
      <ToolHelp kinds={['collar']} tone={why === null ? state.tone : 'info'} ahead={state.ahead || why !== null} testid="collar-help" role="status">
        {why ?? state.help}
        {state.zip && refusing && (
          <button type="button" className="help-action" data-testid="collar-zip" disabled={locked} onClick={() => {
            // The button goes away with what it asks for: the focus passes to the choice it opens.
            group.current?.querySelector<HTMLElement>('[data-testid="finish-collar"]')?.focus();
            onZip();
          }}>
            {strings.collar.zip}
          </button>
        )}
      </ToolHelp>
    </div>
  );
}

/**
 * How the neckline selected is finished, on the body or on the table: one tap changes it, with what it takes the place
 * of, in one step of Annulla. Nothing for any other line, and nothing while the core offers no collar.
 */
export function CollarRow() {
  const client = useClient();
  const pattern = useCoreSlice('pattern');
  const interaction = useCoreSlice('interaction');
  const selection = interaction?.selection ?? null;
  const chip = interaction?.collar;
  const locked = useGestureLocked();
  const own = useMemo(() => collarState(pattern, selection, chip), [pattern, selection, chip, language]);
  if (own === null) return null;
  const state = neckLoss(own, interaction?.losses);
  return (
    <CollarRowView
      state={state}
      locked={locked}
      onChoose={(finish) => {
        if (clientGestureLocked(client)) return;
        for (const cmd of finishTap(state, finish, client.beginGesture())) client.dispatch(cmd);
      }}
      onZip={() => {
        if (clientGestureLocked(client)) return;
        for (const cmd of zipTap(state, client.beginGesture())) client.dispatch(cmd);
      }}
    />
  );
}
