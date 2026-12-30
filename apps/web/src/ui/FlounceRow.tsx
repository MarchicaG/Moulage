import { useEffect, useId, useMemo, useRef, useState } from 'react';
import { useClient, useCoreSlice } from '../core/react';
import type { FlounceView } from '../generated';
import { FLOUNCE_DEPTH_MAX_MM, FLOUNCE_DEPTH_MIN_MM, FLOUNCE_DEPTH_STEP_MM, FLOUNCE_FULLNESS_MAX, FLOUNCE_FULLNESS_MIN } from '../generated';
import { FlounceGesture, WAVES_STEP, type FlouncePart } from '../input/flounceGesture';
import { language } from '../i18n';
import { strings } from '../strings';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { rangeFill } from './rangeFill';
import { GRIP_OUT_PX, WAVES_AWAY_PX, depthText, heldFlounce, flounceState, flounceTap, wavesText, type FlounceGrip, type FlounceState } from './flounceLogic';
import { ToolHelp, useToolShown } from './toolContext';
import { useRangeEnd } from './useRangeEnd';
import { isWorn } from './wornLogic';

/** The switch, its two values in words and one sentence: the view, without the core. */
export function FlounceRowView({ state, locked, onToggle }: { state: FlounceState; locked: boolean; onToggle: () => void }) {
  const help = useId();
  // Off for a reason it keeps the focus, so that the keyboard finds it and hears why.
  return (
    <div className="zip-row flounce-row" data-testid="flounce-row" data-tool="flounce">
      <button type="button" role="switch" className="switch zip-switch" data-testid="flounce-switch" aria-checked={state.on} aria-describedby={help} aria-disabled={state.disabled || undefined} disabled={locked} title={state.help} onClick={state.disabled ? undefined : onToggle}>
        <span className="switch-track" aria-hidden="true">
          <span className="switch-thumb" />
        </span>
        <span>{strings.flounce.name}</span>
        {state.size !== '' && (
          <span className="zip-length" data-testid="flounce-size">
            {state.size}
          </span>
        )}
      </button>
      <ToolHelp kinds={['flounce']} id={help} tone={state.tone} testid="flounce-help">
        {state.help}
      </ToolHelp>
    </div>
  );
}

/**
 * The flounce for the border or the seam selected, on the body or on the table: one tap puts it, one takes it away.
 */
export function FlounceRow({ place }: { place: 'table' | 'lines' }) {
  const client = useClient();
  const pattern = useCoreSlice('pattern');
  const interaction = useCoreSlice('interaction');
  const selection = interaction?.selection ?? null;
  const chip = interaction?.flounce;
  const locked = useGestureLocked();
  const state = useMemo(() => flounceState(pattern, selection, chip, place), [pattern, selection, chip, place, language]);
  const shown = useToolShown('flounce');
  if (state === null || !shown) return null;
  return (
    <>
      <FlounceRowView
        state={state}
        locked={locked}
        onToggle={() => {
          if (clientGestureLocked(client)) return;
          for (const cmd of flounceTap(state, client.beginGesture())) client.dispatch(cmd);
        }}
      />
      {state.on && <KeySliders />}
    </>
  );
}

/** The two handles beside the garment worn, in Corpo, where the table with its own is not: the cloth follows them. */
export function FlounceSliders() {
  const drape = useCoreSlice('drape');
  const flounce = heldFlounce(useCoreSlice('pattern'));
  return drape !== null && isWorn(drape.state) && flounce !== null ? <Sliders flounce={flounce} /> : null;
}

/** The same on the table, where the pointer has the two handles of the ring: for the keyboard, out of sight until then. */
function KeySliders() {
  const flounce = heldFlounce(useCoreSlice('pattern'));
  return flounce === null ? null : <Sliders flounce={flounce} className="key-path" />;
}

function Sliders({ flounce, className }: { flounce: FlounceView; className?: string }) {
  const client = useClient();
  const locked = useGestureLocked();
  // Made and thrown away in an effect: it listens to the frames.
  const gesture = useRef<FlounceGesture | null>(null);
  useEffect(() => {
    const own = new FlounceGesture(client);
    gesture.current = own;
    return () => {
      own.dispose();
      gesture.current = null;
    };
  }, [client]);
  return (
    <section role="group" className={className} aria-label={strings.flounce.name} data-testid="flounce-sliders">
      <h2>{strings.flounce.name}</h2>
      <Handle part="depth" flounce={flounce} value={flounce.depthMm} text={depthText(flounce.depthMm)} locked={locked} gesture={gesture} />
      <Handle part="waves" flounce={flounce} value={flounce.askedFullness} text={wavesText(flounce.fullness)} locked={locked} gesture={gesture} />
    </section>
  );
}

const RANGE = {
  depth: { min: FLOUNCE_DEPTH_MIN_MM, max: FLOUNCE_DEPTH_MAX_MM, step: FLOUNCE_DEPTH_STEP_MM },
  waves: { min: FLOUNCE_FULLNESS_MIN, max: FLOUNCE_FULLNESS_MAX, step: WAVES_STEP },
} as const;

function Handle({ part, flounce, value, text, locked, gesture }: { part: FlouncePart; flounce: FlounceView; value: number; text: string; locked: boolean; gesture: { current: FlounceGesture | null } }) {
  const [local, setLocal] = useState<number | null>(null);
  useEffect(() => setLocal(null), [value]);
  const slider = useRef<HTMLInputElement>(null);
  const end = useMemo(
    () => () => gesture.current?.end(),
    [gesture],
  );
  useRangeEnd(slider, end, [end]);
  const { min, max, step } = RANGE[part];
  const shown = local ?? value;
  return (
    <label className="flounce-handle">
      <span>{strings.flounce.sliders[part]}</span>
      <input
        ref={slider}
        type="range"
        data-testid={`flounce-slider-${part}`}
        aria-valuetext={text}
        min={min}
        max={max}
        step={step}
        disabled={locked}
        value={shown}
        style={rangeFill(shown, min, max)}
        onChange={(e) => {
          const own = gesture.current;
          if (own === null || locked) return;
          const v = Number(e.target.value);
          if (!own.active) own.begin(flounce);
          setLocal(v);
          own.to(part, v);
        }}
      />
      <output data-testid={`flounce-value-${part}`}>{text}</output>
    </label>
  );
}

/**
 * The two handles on the outer edge of the first ring: a round grip that pulls it deeper, and beside it one with a
 * wave that goes sideways. They keep their size on screen at any zoom.
 */
export function FlounceGrips({ grip, scale }: { grip: FlounceGrip; scale: number }) {
  const angle = (Math.atan2(grip.out[1], grip.out[0]) * 180) / Math.PI;
  const across = (Math.atan2(grip.side[1], grip.side[0]) * 180) / Math.PI;
  const [dx, dy] = [grip.side[0] * WAVES_AWAY_PX, grip.side[1] * WAVES_AWAY_PX];
  // Just outside the edge, as the handle of the hem: inside is the name of the ring.
  const off = GRIP_OUT_PX / scale;
  return (
    <g transform={`translate(${grip.at[0] + grip.out[0] * off} ${grip.at[1] + grip.out[1] * off}) scale(${1 / scale})`}>
      <g className="pt-handle pt-slider pt-flounce" data-hit="flounce" data-flounce="depth" data-testid="flounce-handle-depth">
        <title>{strings.flounce.handles.depth}</title>
        <circle className="pt-handle-hit" r={24} />
        <circle className="pt-flounce-dot" r={13} />
        <path className="pt-handle-arrow" transform={`rotate(${angle})`} d="M-3.5 -3.5L-7 0L-3.5 3.5M3.5 -3.5L7 0L3.5 3.5M-7 0H7" />
      </g>
      <g className="pt-handle pt-slider pt-flounce" transform={`translate(${dx} ${dy})`} data-hit="flounce" data-flounce="waves" data-testid="flounce-handle-waves">
        <title>{strings.flounce.handles.waves}</title>
        <circle className="pt-handle-hit" r={24} />
        <rect className="pt-flounce-dot" x={-17} y={-12} width={34} height={24} rx={12} transform={`rotate(${across})`} />
        <path className="pt-handle-arrow" transform={`rotate(${across})`} d="M-11 0Q-8.25 -7 -5.5 0T0 0T5.5 0T11 0" />
      </g>
    </g>
  );
}
