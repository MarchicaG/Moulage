import { useEffect, useRef, useState } from 'react';
import { useClient } from '../core/react';
import { strings } from '../strings';
import { hemsNoticeDue, pageStorage } from './fileLogic';
import { pushToast, toastMs, toastText, type Toast, type ToastAction } from './linesLogic';

const noticeListeners = new Set<(text: string, action?: ToastAction) => void>();

/** A notice of the UI itself (not a refusal): shown like the toasts of the core, in neutral colours. */
export function notify(text: string, action?: ToastAction): void {
  // Before the toasts are on screen (at startup): kept for them.
  if (noticeListeners.size === 0) early.push([text, action]);
  for (const l of noticeListeners) l(text, action);
}
const early: Array<[string, ToastAction | undefined]> = [];

/** Short notices for what the core refuses or repairs: no dialogs, they go away by themselves. */
export function Toasts() {
  const client = useClient();
  const [toasts, setToasts] = useState<Toast[]>([]);
  const next = useRef(0);
  const timers = useRef(new Map<number, ReturnType<typeof setTimeout>>());

  useEffect(() => {
    const live = timers.current;
    const show = (text: string, notice: boolean, action?: ToastAction) => {
      const id = ++next.current;
      setToasts((list) => {
        const added = pushToast(list, id, text, notice, action);
        // Drop the timers of toasts that are gone (replaced by the same text, or pushed out).
        for (const [k, t] of live) {
          if (!added.some((x) => x.id === k)) {
            clearTimeout(t);
            live.delete(k);
          }
        }
        return added;
      });
      live.set(
        id,
        setTimeout(() => {
          live.delete(id);
          setToasts((list) => list.filter((t) => t.id !== id));
        }, toastMs(text, action !== undefined)),
      );
    };
    const off = client.onEvent((e) => {
      const text = toastText(e);
      if (text !== null) show(text, false);
      if (e.type === 'hemsWidened' && hemsNoticeDue(pageStorage())) show(strings.file.hemsWidened, true);
    });
    const onNotice = (text: string, action?: ToastAction) => show(text, true, action);
    noticeListeners.add(onNotice);
    for (const [text, action] of early.splice(0)) onNotice(text, action);
    return () => {
      off();
      noticeListeners.delete(onNotice);
      for (const t of live.values()) clearTimeout(t);
      live.clear();
    };
  }, [client]);

  return (
    <div className="toasts" data-testid="toasts" role="status" aria-live="polite" aria-label={strings.notices}>
      {toasts.map((t) => (
        <div key={t.id} className={t.notice ? 'toast notice' : 'toast'} data-testid="toast">
          {t.text}
          {t.action !== undefined && (
            <button
              className="toast-action"
              data-testid="toast-action"
              onClick={() => {
                t.action?.run();
                setToasts((list) => list.filter((x) => x.id !== t.id));
              }}
            >
              {t.action.label}
            </button>
          )}
        </div>
      ))}
    </div>
  );
}
