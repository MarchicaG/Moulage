import { useEffect, type DependencyList, type RefObject } from 'react';

/** Calls `end` when a drag of the range input `ref` is over, however it ends: let go, left, cancelled, the page hidden or the input gone. */
export function useRangeEnd(ref: RefObject<HTMLInputElement | null>, end: () => void, deps: DependencyList): void {
  useEffect(() => {
    const el = ref.current;
    if (el === null) return;
    const done = () => end();
    const onVisibility = () => {
      if (document.visibilityState === 'hidden') done();
    };
    const events = ['change', 'blur', 'pointercancel', 'lostpointercapture'] as const;
    for (const e of events) el.addEventListener(e, done);
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      for (const e of events) el.removeEventListener(e, done);
      document.removeEventListener('visibilitychange', onVisibility);
      done();
    };
  }, deps); // eslint-disable-line react-hooks/exhaustive-deps
}
