import { useEffect, useMemo, useRef, useState } from 'react';
import type { MeasurementView } from '../generated';
import { useClient } from '../core/react';
import { SliderGesture } from '../input/slider';
import { cmToMm, formatCm, mmToCm, sliderMaxCm, sliderMinCm, STEP_CM, typedMeasure } from '../input/units';
import { fmt } from '../i18n';
import { strings } from '../strings';
import { rangeFill } from './rangeFill';
import { clientGestureLocked, useGestureLocked } from './gestureLock';

/**
 * One measurement: name, slider and value in cm, which can also be typed (Enter or leaving the field takes it, Esc
 * does not; past an end of the slider it stops there and the row says so). The value follows the pointer while dragging
 * and the core's value wins when it arrives. Touching or focusing the row lights the ring on the
 * body (`highlightMeasurement`); leaving it turns the ring off.
 */
export function MeasureRow({ view }: { view: MeasurementView }) {
  const client = useClient();
  const key = view.key;
  const locked = useGestureLocked();
  const [local, setLocal] = useState<number | null>(null);
  useEffect(() => setLocal(null), [view.valueMm]);
  const gesture = useMemo(
    () => new SliderGesture(() => client.beginGesture(), (cmd) => client.dispatch(cmd)),
    [client],
  );

  // The ring is on or off; commands go out only when that changes.
  const lit = useRef(false);
  const light = (on: boolean) => {
    if (lit.current === on) return;
    lit.current = on;
    client.dispatch({ type: 'highlightMeasurement', key: on ? key : null });
  };

  const slider = useRef<HTMLInputElement>(null);
  useEffect(() => {
    const el = slider.current;
    if (el === null) return;
    // The drag ended or was interrupted: the gesture closes keeping the value (D23). The native
    // `change` fires once at the release (or on each keyboard step).
    const release = () => gesture.release();
    const end = () => gesture.interrupt();
    const onVisibility = () => {
      if (document.visibilityState === 'hidden') end();
    };
    el.addEventListener('change', release);
    el.addEventListener('blur', end);
    el.addEventListener('pointercancel', end);
    el.addEventListener('lostpointercapture', end);
    window.addEventListener('blur', end);
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      el.removeEventListener('change', release);
      el.removeEventListener('blur', end);
      el.removeEventListener('pointercancel', end);
      el.removeEventListener('lostpointercapture', end);
      window.removeEventListener('blur', end);
      document.removeEventListener('visibilitychange', onVisibility);
      end();
    };
  }, [gesture]);
  // Leaving the panel with the ring on (mode change, unmount) turns it off.
  useEffect(() => () => light(false), []); // eslint-disable-line react-hooks/exhaustive-deps

  // What is being typed, until it is taken; and the end of the slider a typed value was brought back to.
  const [draft, setDraft] = useState<string | null>(null);
  const [limit, setLimit] = useState<'min' | 'max' | null>(null);
  const take = () => {
    setDraft(null);
    if (draft === null || clientGestureLocked(client)) return;
    const typed = typedMeasure(draft, view.minMm, view.maxMm);
    if (typed === null) return;
    setLimit(typed.limit);
    if (typed.mm === Math.round(view.valueMm)) return;
    gesture.resume();
    if (gesture.change(key, typed.mm)) setLocal(typed.mm);
    gesture.release();
  };

  const shown = local ?? view.valueMm;
  const name = strings.measurement[key];
  return (
    <div className="measure" data-testid={`measure-${key}`} data-reached={view.reached}>
      <div className="measure-head">
        <span>{name}</span>
        <span className="measure-typed">
          <input
            type="text"
            inputMode="decimal"
            autoComplete="off"
            data-testid={`measure-${key}-value`}
            aria-label={`${name}, cm`}
            disabled={locked}
            value={draft ?? fmt.num(mmToCm(shown), 1)}
            onFocus={(e) => {
              light(true);
              e.currentTarget.select();
            }}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') e.currentTarget.blur();
              else if (e.key === 'Escape') setDraft(null);
            }}
            onBlur={() => {
              take();
              light(false);
            }}
          />
          cm
        </span>
      </div>
      <input
        ref={slider}
        data-testid={`measure-${key}-slider`}
        aria-label={name}
        type="range"
        disabled={locked}
        min={sliderMinCm(view.minMm)}
        max={sliderMaxCm(view.maxMm)}
        step={STEP_CM}
        value={mmToCm(shown)}
        style={rangeFill(shown, view.minMm, view.maxMm)}
        onPointerDown={() => {
          gesture.resume();
          light(true);
        }}
        onPointerUp={() => light(false)}
        onPointerCancel={() => light(false)}
        onFocus={() => light(true)}
        onBlur={() => light(false)}
        onKeyDown={(e) => {
          // Esc during a drag cancels the whole gesture and restores the value from before it.
          if (e.key === 'Escape') {
            if (gesture.cancel()) setLocal(null);
          } else {
            gesture.resume();
            light(true);
          }
        }}
        // React's `onChange` is the native `input` event: it fires on every step of a drag.
        onChange={(e) => {
          if (clientGestureLocked(client)) return;
          const valueMm = cmToMm(Number(e.target.value));
          setLimit(null);
          if (gesture.change(key, valueMm)) setLocal(valueMm);
        }}
      />
      {limit !== null && (
        <p className="measure-miss" data-testid={`measure-${key}-limit`} role="status">
          {strings.measureLimit[limit](formatCm(limit === 'min' ? sliderMinCm(view.minMm) * 10 : sliderMaxCm(view.maxMm) * 10))}
        </p>
      )}
      {!view.reached && (
        <p className="measure-miss" data-testid={`measure-${key}-miss`}>
          <span aria-hidden="true">{'⚠'}</span> {strings.notReached} {formatCm(view.actualMm)}
        </p>
      )}
    </div>
  );
}
