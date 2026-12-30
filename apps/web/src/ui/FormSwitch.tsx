import type { CoreClient } from '../core/client';
import { useClient, useCoreSlice } from '../core/react';
import { strings } from '../strings';
import { clientGestureLocked, useGestureLocked } from './gestureLock';

/** One tap: the form goes from on to off or back, in a gesture of its own (one step of Annulla). */
export function toggleForm(client: Pick<CoreClient, 'getState' | 'beginGesture' | 'dispatch'>): void {
  if (clientGestureLocked(client)) return;
  const gesture = client.beginGesture();
  const amount = (client.getState()?.avatar.form ?? 1) > 0 ? 0 : 1;
  client.dispatch({ type: 'edit', edit: { type: 'setForm', amount }, gesture });
  client.dispatch({ type: 'endGesture', gesture });
}

/**
 * "Manichino": on, lines and flattening work on the tailor's form; off, on the skin. One tap is
 * one `setForm` (1 or 0) in its own gesture, so it is one step of Annulla.
 */
export function FormSwitch() {
  const avatar = useCoreSlice('avatar');
  const client = useClient();
  const locked = useGestureLocked();
  if (avatar === null) return null;
  const on = avatar.form > 0;
  return (
    <div className="form-switch" data-testid="form-switch-row">
      <button
        type="button"
        role="switch"
        className="switch"
        data-testid="form-switch"
        aria-checked={on}
        disabled={locked}
        onClick={() => toggleForm(client)}
      >
        <span className="switch-track" aria-hidden="true">
          <span className="switch-thumb" />
        </span>
        <span>{strings.form}</span>
      </button>
      <p className="form-help" data-testid="form-help">
        {on ? strings.formHelp.on : strings.formHelp.off}
      </p>
    </div>
  );
}
