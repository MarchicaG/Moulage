import { useId, useMemo, useRef } from 'react';
import { useClient, useCoreSlice } from '../core/react';
import { BAND_HEIGHT_MAX_MM, BAND_HEIGHT_MIN_MM, BAND_STEP_MM, CUFF_HEIGHT_MAX_MM, CUFF_HEIGHT_MIN_MM } from '../generated';
import { language } from '../i18n';
import { strings } from '../strings';
import { BandGesture, bandHeight, bandState, type BandState } from './bandLogic';
import type { CuffState } from './collarLogic';
import { elasticOff, elasticOn, elasticWidth, type ElasticState } from './elasticLogic';
import { bandTap, facingState, inOneStep } from './facingLogic';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { withLoss } from './lossLogic';
import { rangeFill } from './rangeFill';
import { ToolHelp, useToolShown } from './toolContext';
import { useRangeEnd } from './useRangeEnd';

const RANGE = {
  band: { min: BAND_HEIGHT_MIN_MM, max: BAND_HEIGHT_MAX_MM },
  cuff: { min: CUFF_HEIGHT_MIN_MM, max: CUFF_HEIGHT_MAX_MM },
} as const;

/** The switch "Cinturino", "Polsino" or "Elastico", its height with the slider that drags it, and one sentence: the view, without the core. */
export function BandRowView({
  kind = 'band',
  state,
  locked,
  onToggle,
  onHeight,
  onEnd,
  className = '',
}: {
  kind?: 'band' | 'cuff' | 'elastic';
  state: BandState | CuffState | ElasticState;
  locked: boolean;
  onToggle: () => void;
  onHeight: (mm: number) => void;
  onEnd: () => void;
  className?: string;
}) {
  const slider = useRef<HTMLInputElement>(null);
  const drags = state.on && state.holds;
  useRangeEnd(slider, onEnd, [onEnd, drags]);
  const { min, max } = 'range' in state ? state.range : RANGE[kind === 'cuff' ? 'cuff' : 'band'];
  const size = (kind === 'elastic' ? elasticWidth : bandHeight)(state.heightMm);
  const help = useId();
  // It keeps the focus, so that the keyboard finds it and hears why.
  const off = 'disabled' in state && state.disabled;
  return (
    <div className={`zip-row band-row ${kind === 'band' ? '' : `${kind}-row `}${className}`.trim()} data-testid={`${kind}-row`} data-tool={kind}>
      <button type="button" role="switch" className="switch zip-switch" data-testid={`${kind}-switch`} aria-checked={state.on} aria-describedby={help} aria-disabled={off || undefined} disabled={locked} onClick={off ? undefined : onToggle}>
        <span className="switch-track" aria-hidden="true">
          <span className="switch-thumb" />
        </span>
        <span>{strings[kind].name}</span>
        {drags && (
          <span className="zip-length" data-testid={`${kind}-height`}>
            {size}
          </span>
        )}
      </button>
      {drags && (
        <input
          ref={slider}
          type="range"
          className="band-slider"
          data-testid={`${kind}-slider`}
          aria-label={strings[kind].slider}
          aria-valuetext={size}
          min={min}
          max={max}
          step={BAND_STEP_MM}
          disabled={locked}
          value={state.heightMm}
          style={rangeFill(state.heightMm, min, max)}
          onChange={(e) => onHeight(Number(e.target.value))}
        />
      )}
      <ToolHelp kinds={[kind]} id={help} tone={state.tone} testid={`${kind}-help`}>
        {state.help}
      </ToolHelp>
    </div>
  );
}

/**
 * "Cinturino" for the waist selected, on the body or on the table: one tap puts a band, one takes it away,
 * a drag of the slider is its height; each is one step of Annulla. Nothing for any other line.
 */
export function BandRow({ className }: { className?: string }) {
  const client = useClient();
  const pattern = useCoreSlice('pattern');
  const interaction = useCoreSlice('interaction');
  const selection = interaction?.selection ?? null;
  const locked = useGestureLocked();
  const gesture = useMemo(() => new BandGesture(() => client.beginGesture(), (c) => client.dispatch(c)), [client]);
  const end = useMemo(() => () => gesture.close(), [gesture]);
  const state = useMemo(() => bandState(pattern, selection), [pattern, selection, language]);
  const shown = useToolShown('band');
  if (state === null || !shown) return null;
  return (
    <BandRowView
      state={withLoss(state, interaction?.losses?.band, 'elastic')}
      locked={locked}
      className={className}
      onToggle={() => {
        if (clientGestureLocked(client)) return;
        gesture.close();
        // A facing or an elastic on the same border goes away with it: one choice, one step of Annulla.
        const elastic = state.on ? null : elasticOn(pattern, state.curve);
        inOneStep(() => client.beginGesture(), (c) => client.dispatch(c), bandTap(state, facingState(pattern, selection)?.entry ?? null), elastic);
      }}
      onHeight={(mm) => {
        if (!clientGestureLocked(client)) gesture.change(state.curve, mm);
      }}
      onEnd={end}
    />
  );
}
