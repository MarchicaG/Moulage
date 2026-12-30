import { useId, useState } from 'react';
import type { ClosureChip } from '../generated';
import { useClient, useCoreSlice } from '../core/react';
import type { FlyState } from './flyLogic';
import { strings } from '../strings';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { seamLoss } from './lossLogic';
import { lastChanged, oneHelp, slitState, type SeamSwitch } from './slitLogic';
import { ToolHelp, useToolPlace, useToolShown } from './toolContext';
import { zipState, type ZipState } from './zipLogic';

interface SwitchProps {
  kind: SeamSwitch;
  state: ZipState;
  locked: boolean;
  /** The sentence that describes it. */
  help: string;
  onToggle: () => void;
}

function SeamSwitchButton({ kind, state, locked, help, onToggle }: SwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      className={`switch zip-switch ${kind}-on`}
      data-testid={`${kind}-switch`}
      aria-checked={state.on}
      data-tool={kind}
      aria-describedby={help}
      aria-disabled={state.disabled || undefined}
      disabled={locked}
      onClick={state.disabled ? undefined : onToggle}
    >
      <span className="switch-track" aria-hidden="true">
        <span className="switch-thumb" />
      </span>
      <span>{strings[kind].name}</span>
      {state.length !== '' && (
        <span className="zip-length" data-testid={`${kind}-length`}>
          {state.length}
        </span>
      )}
    </button>
  );
}

function SeamHelp({ kinds, kind, state, loss, help }: Pick<SwitchProps, 'kind' | 'state' | 'help'> & { kinds: readonly SeamSwitch[]; loss: string | null }) {
  // What a tap takes away goes before what the switch is for.
  const text = loss === null ? state.help : state.on || state.tone === 'warn' ? `${state.help} ${loss}` : loss;
  return (
    <ToolHelp kinds={kinds} id={help} tone={loss === null ? state.tone : 'warn'} testid={`${kind}-help`}>
      {text}
    </ToolHelp>
  );
}

/**
 * The switches "Cerniera" and "Spacco" of a seam, each with its length: the view, without the core. The two are
 * side by side with one sentence only: a row of their own would push the pieces down under the finger that selects.
 * One that is behind "More" is `null`.
 */
export function ZipRowView({
  zip,
  slit,
  last = null,
  loss = null,
  locked,
  onToggle,
  onFly,
  className = '',
}: {
  zip: ZipState | null;
  slit: ZipState | null;
  /** The switch changed last on this seam. */
  last?: SeamSwitch | null;
  /** What a tap on them would take off the pattern. */
  loss?: string | null;
  locked: boolean;
  onToggle: (kind: SeamSwitch) => void;
  onFly: () => void;
  className?: string;
}) {
  const id = useId();
  const button = (kind: SeamSwitch, state: ZipState) => <SeamSwitchButton kind={kind} state={state} locked={locked} help={id} onToggle={() => onToggle(kind)} />;
  const fly = zip?.fly === undefined ? null : <FlySwitchButton state={zip.fly} locked={locked} onToggle={onFly} />;
  if (zip !== null && slit !== null) {
    const help = oneHelp(zip, slit, last);
    return (
      <div className={`zip-row ${className}`.trim()} data-testid="zip-row">
        <div className="zip-pair">
          {button('zip', zip)}
          {fly}
          {button('slit', slit)}
        </div>
        <SeamHelp {...help} kinds={['zip', 'slit']} help={id} loss={loss} />
      </div>
    );
  }
  const [kind, state] = zip !== null ? (['zip', zip] as const) : (['slit', slit] as const);
  if (state === null) return null;
  return (
    <div className={`zip-row ${className}`.trim()} data-testid="zip-row">
      {button(kind, state)}
      {fly}
      <SeamHelp kind={kind} kinds={[kind]} state={state} help={id} loss={loss} />
    </div>
  );
}

/** "Coperta dalla patta", beside the zip it covers. */
function FlySwitchButton({ state, locked, onToggle }: { state: FlyState; locked: boolean; onToggle: () => void }) {
  return (
    <button type="button" role="switch" className="switch zip-switch fly-on" data-testid="fly-switch" aria-checked={state.on} disabled={locked} onClick={onToggle}>
      <span className="switch-track" aria-hidden="true">
        <span className="switch-thumb" />
      </span>
      <span>{strings.fly.name}</span>
    </button>
  );
}

/** Which of the two switches changed last while the same seam is selected. */
function useLastChanged(zip: ClosureChip | undefined, slit: ClosureChip | undefined): SeamSwitch | null {
  const [seen, setSeen] = useState<{ zip?: ClosureChip; slit?: ClosureChip; last: SeamSwitch | null }>({ zip, slit, last: null });
  if (seen.zip === zip && seen.slit === slit) return seen.last;
  const last = lastChanged(seen, { zip, slit }, seen.last);
  setSeen({ zip, slit, last });
  return last;
}

/**
 * "Cerniera" and, on a seam that rises from a hem, "Spacco" for the seam selected, on the body or on the table: one
 * tap puts what the core proposes, one takes it away; each is one step of Annulla. Nothing when no seam is selected.
 * Where the core offers a fly for the zip, "Coperta dalla patta" is beside it: off, the zip stays.
 */
export function ZipRow({ className }: { className?: string }) {
  const client = useClient();
  const interaction = useCoreSlice('interaction');
  const pattern = useCoreSlice('pattern');
  const locked = useGestureLocked();
  const changed = useLastChanged(interaction?.closure, interaction?.slit);
  const asked = useToolPlace()?.asked;
  const last = asked === 'zip' || asked === 'slit' ? asked : changed;
  const inSight = { zip: useToolShown('zip'), slit: useToolShown('slit') };
  const zip = zipState(interaction?.closure, pattern);
  const slit = slitState(interaction?.slit, interaction?.mode);
  if (zip === null) return null;
  const [shownZip, shownSlit] = [inSight.zip ? zip : null, inSight.slit ? slit : null];
  if (shownZip === null && shownSlit === null) return null;
  return (
    <ZipRowView
      zip={shownZip}
      slit={shownSlit}
      last={last}
      loss={seamLoss(shownZip, shownSlit, interaction?.losses)}
      locked={locked}
      className={className}
      onFly={() => {
        const fly = zip.fly;
        if (fly !== undefined && !clientGestureLocked(client)) client.dispatch({ type: 'setFly', curve: fly.curve, on: !fly.on, gesture: client.beginGesture() });
      }}
      onToggle={(kind) => {
        if (clientGestureLocked(client)) return;
        const gesture = client.beginGesture();
        if (kind === 'zip') client.dispatch({ type: 'setZip', curve: zip.curve, on: !zip.on, gesture });
        else if (slit !== null) client.dispatch({ type: 'setSlit', curve: slit.curve, on: !slit.on, gesture });
      }}
    />
  );
}
