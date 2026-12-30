import { useEffect, useMemo, useRef, useState } from 'react';
import type { Command, GestureId } from '../generated';
import { useClient, useCoreSlice } from '../core/react';
import { strings } from '../strings';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { rangeFill } from './rangeFill';
import { useRangeEnd } from './useRangeEnd';

/** "+63 mm al seno · +62 in vita · +64 ai fianchi", the gains as the core reports them, of the girths the garment `reaches`; `''` for none. */
export function easeGainText(gain: readonly [number, number, number], reaches: readonly [boolean, boolean, boolean]): string {
  const said = strings.ease.at.flatMap((at, i) => (reaches[i] === true ? [{ mm: Math.round(gain[i] ?? 0), at }] : []));
  return said.map(({ mm, at }, i) => `+${mm}${i === 0 ? ' mm' : ''} ${at}`).join(' · ');
}

/** The gesture of one drag of the ease slider: one `setEase` per step, one `endGesture` at the release. */
export class EaseGesture {
  private gesture: GestureId | null = null;
  constructor(
    private readonly newGesture: () => GestureId,
    private readonly emit: (cmd: Command) => void,
  ) {}
  get open(): GestureId | null {
    return this.gesture;
  }
  change(mm: number): void {
    this.gesture ??= this.newGesture();
    this.emit({ type: 'edit', edit: { type: 'setEase', mm }, gesture: this.gesture });
  }
  close(): void {
    const g = this.gesture;
    if (g === null) return;
    this.gesture = null;
    this.emit({ type: 'endGesture', gesture: g });
  }
}

/**
 * "Vestibilità": four chips and a slider from 0 to the largest ease of the core (`easeMaxMm`); each chip is one gesture, each drag of the
 * slider is one gesture (one step of Annulla). The gains on the girths come from the core as they are.
 */
export function EaseControl() {
  const avatar = useCoreSlice('avatar');
  const client = useClient();
  const locked = useGestureLocked();
  const [local, setLocal] = useState<number | null>(null);
  const mm = avatar?.easeMm;
  useEffect(() => setLocal(null), [mm]);
  const gesture = useMemo(() => new EaseGesture(() => client.beginGesture(), (c) => client.dispatch(c)), [client]);
  const slider = useRef<HTMLInputElement>(null);
  useRangeEnd(slider, () => gesture.close(), [gesture, avatar === null]);
  if (avatar === null) return null;
  const shown = local ?? avatar.easeMm;
  const gain = avatar.easeGainMm;
  const any = shown > 0 || gain.some((g) => g > 0);
  return (
    <div className="ease" data-testid="ease">
      <div className="measure-head">
        <span>{strings.ease.title}</span>
        <output data-testid="ease-value">{`${Math.round(shown)} mm`}</output>
      </div>
      <div className="segments ease-chips" role="group" aria-label={strings.ease.title}>
        {strings.ease.presets.map((p) => (
          <button
            key={p.mm}
            className="chip"
            data-testid={`ease-${p.mm}`}
            aria-pressed={avatar.easeMm === p.mm}
            disabled={locked}
            onClick={() => {
              if (clientGestureLocked(client)) return;
              const g = client.beginGesture();
              client.dispatch({ type: 'edit', edit: { type: 'setEase', mm: p.mm }, gesture: g });
              client.dispatch({ type: 'endGesture', gesture: g });
            }}
          >
            {p.name}
          </button>
        ))}
      </div>
      <input
        ref={slider}
        data-testid="ease-slider"
        aria-label={strings.ease.slider}
        type="range"
        min={0}
        max={avatar.easeMaxMm}
        step={1}
        disabled={locked}
        value={shown}
        style={rangeFill(shown, 0, avatar.easeMaxMm)}
        onChange={(e) => {
          if (clientGestureLocked(client)) return;
          const v = Number(e.target.value);
          setLocal(v);
          gesture.change(v);
        }}
      />
      <p className="ease-gain" data-testid="ease-gain">
        {any ? easeGainText(gain, avatar.easeReaches) : strings.ease.none}
      </p>
      {avatar.waistHeld && (
        <p className="form-help" data-testid="ease-waist">
          {strings.ease.waistHeld}
        </p>
      )}
      {avatar.bustHeld && (
        <p className="form-help" data-testid="ease-bust">
          {strings.ease.bustHeld}
        </p>
      )}
      <p className="form-help" data-testid="ease-help">
        {strings.ease.help}
      </p>
    </div>
  );
}
