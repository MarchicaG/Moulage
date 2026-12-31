import type { CoreClient } from '../core/client';
import type { DrapeState, FabricPreset, Mode } from '../generated';
import { strings } from '../strings';
import { clientGestureLocked } from './gestureLock';

const KEY = 'moulage.worn';
/** The cloth was pulled once in this browser. */
const PULLED_KEY = 'moulage.clothPulled';
/** This session only: the person turned the switch off, so opening an example leaves it off. */
const DECLINED_KEY = 'moulage.wornDeclined';

/** The garment is on the body (or getting there): the switch is on. */
export function isWorn(state: DrapeState): boolean {
  return state.type === 'preparing' || state.type === 'falling' || state.type === 'still';
}

/** The garment is on screen, falling or still: what the pointer may take in Corpo. */
export function clothShown(state: DrapeState | undefined): boolean {
  return state?.type === 'falling' || state?.type === 'still';
}

/** The person pulled the cloth once in this browser: the hint is not needed any more. */
export function readPulled(storage: Pick<Storage, 'getItem'> | null = browserStorage()): boolean {
  try {
    return storage?.getItem(PULLED_KEY) === '1';
  } catch {
    return false;
  }
}

export function storePulled(storage: Pick<Storage, 'setItem'> | null = browserStorage()): void {
  try {
    storage?.setItem(PULLED_KEY, '1');
  } catch {
    // private mode or full: the hint shows again next time
  }
}

/** The hint "drag the cloth": in Corpo with the garment on screen, until the cloth is pulled for the first time. */
export function showPullHint(mode: Mode, state: DrapeState, pulled: boolean): boolean {
  return mode === 'body' && clothShown(state) && !pulled;
}

/** How the cloth is pulled here: a finger rests on it first, a mouse drags it. */
export function pullHintText(coarse = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches): string {
  return coarse ? strings.worn.pullHintTouch : strings.worn.pullHint;
}

/**
 * The switch as the core holds it: on from the tap until the next tap, whatever the garment is doing.
 * A garment that cannot go on (`unavailable`) is still asked for, so the switch shows on, with the
 * sentence beside it, and a tap turns it off.
 */
export function isSwitchedOn(state: DrapeState): boolean {
  return state.type !== 'off';
}

/** The state in words beside the switch; `null` when it is off or unavailable. */
export function wornStateText(state: DrapeState): string | null {
  return isWorn(state) ? strings.worn.state[state.type as 'preparing' | 'falling' | 'still'] : null;
}

/**
 * The short sentence when the garment cannot go on, by reason; `null` otherwise. A garment that slid off with the
 * mirror off (`mirror` is the switch "Specchio" as the core sends it in `lines`) also says to turn it on.
 */
export function wornNote(state: DrapeState, mirror = true): string | null {
  if (state.type !== 'unavailable') return null;
  const note = strings.worn.unavailable[state.reason];
  return state.reason === 'fellOff' && !mirror ? `${note} ${strings.worn.fellOffMirror}` : note;
}

/** "Rimetti addosso" is offered while the garment is falling or still, and when it blew up or slid off (the core tries again, D94b). */
export function canRedrape(state: DrapeState): boolean {
  return state.type === 'falling' || state.type === 'still' || (state.type === 'unavailable' && (state.reason === 'unstable' || state.reason === 'fellOff'));
}

/** The remembered switch: view state of this browser, not of the document. Any storage failure reads as off. */
export function readStoredWorn(storage: Pick<Storage, 'getItem'> | null = browserStorage()): boolean {
  try {
    return storage?.getItem(KEY) === '1';
  } catch {
    return false;
  }
}

export function storeWorn(on: boolean, storage: Pick<Storage, 'setItem'> | null = browserStorage()): void {
  try {
    storage?.setItem(KEY, on ? '1' : '0');
  } catch {
    // private mode or full: the switch just is not remembered
  }
}

function browserStorage(): Storage | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage;
  } catch {
    return null;
  }
}

/** At start: sends the remembered switch to the core (nothing when it was off). */
export function restoreWorn(client: Pick<CoreClient, 'dispatch'>, storage?: Pick<Storage, 'getItem'> | null): void {
  if (readStoredWorn(storage)) client.dispatch({ type: 'setWorn', on: true });
}

/** A tap on the switch: asks the core for the opposite of what it shows, and remembers the choice. */
export function toggleWorn(
  client: Pick<CoreClient, 'dispatch' | 'getState'>,
  storage?: Pick<Storage, 'setItem'> | null,
  session: Pick<Storage, 'setItem'> = sessionMemory(),
): void {
  const on = !isSwitchedOn(client.getState()?.drape.state ?? { type: 'off' });
  client.dispatch({ type: 'setWorn', on });
  storeWorn(on, storage);
  try {
    session.setItem(DECLINED_KEY, on ? '0' : '1');
  } catch {
    // full or forbidden: the next example turns the switch on again
  }
}

/**
 * An example was just opened, or an elastic put: turns "Addosso" on so the garment is seen to fall. Not after the person turned it
 * off in this session, nor with `?addosso=no` (tests). If the first fall cannot go on (weak device, garment not
 * ready) the switch goes off again, so nothing new is said. Not remembered: it is not the person's choice.
 */
export function wearNow(
  client: Pick<CoreClient, 'dispatch' | 'getState' | 'subscribe'>,
  {
    search = typeof window === 'undefined' ? '' : window.location.search,
    storage,
    session = sessionMemory(),
  }: { search?: string; storage?: Pick<Storage, 'getItem'> | null; session?: Pick<Storage, 'getItem'> } = {},
): void {
  if (new URLSearchParams(search).get('addosso') === 'no') return;
  // A remembered switch is on already, or about to be (`restoreWorn`).
  if (readDeclined(session) || readStoredWorn(storage)) return;
  if (isSwitchedOn(client.getState()?.drape.state ?? { type: 'off' })) return;
  // The core may publish "off" before it has read the command: only an "off" after "on" ends the watch.
  let wasOn = false;
  let done = false;
  const check = () => {
    const state = client.getState()?.drape.state;
    if (done || state === undefined) return;
    if (state.type !== 'off') wasOn = true;
    if (state.type === 'still' || state.type === 'unavailable' || (state.type === 'off' && wasOn)) {
      done = true;
      unsubscribe();
      if (state.type === 'unavailable') client.dispatch({ type: 'setWorn', on: false });
    }
  };
  const unsubscribe = client.subscribe(check);
  client.dispatch({ type: 'setWorn', on: true });
  check();
}

function readDeclined(session: Pick<Storage, 'getItem'>): boolean {
  try {
    return session.getItem(DECLINED_KEY) === '1';
  } catch {
    return false;
  }
}

const fallback = new Map<string, string>();

/** `sessionStorage`, which lasts across a reload of the tab; in memory where there is none. */
function sessionMemory(): Pick<Storage, 'getItem' | 'setItem'> {
  try {
    if (typeof window !== 'undefined' && window.sessionStorage) return window.sessionStorage;
  } catch {
    // forbidden: in memory
  }
  return { getItem: (k) => fallback.get(k) ?? null, setItem: (k, v) => void fallback.set(k, v) };
}

/** The fabrics are offered while the garment is worn: off or unavailable, the choice would change nothing to see. */
export function showFabrics(state: DrapeState): boolean {
  return isWorn(state);
}

/** A tap on a fabric: one step of Annulla; the one already on sends nothing, nor does a tap while a gesture with the pointer is open. */
export function chooseFabric(client: Pick<CoreClient, 'dispatch' | 'getState' | 'beginGesture'>, fabric: FabricPreset): void {
  if (clientGestureLocked(client) || client.getState()?.avatar.fabric === fabric) return;
  const g = client.beginGesture();
  client.dispatch({ type: 'edit', edit: { type: 'setFabric', fabric }, gesture: g });
  client.dispatch({ type: 'endGesture', gesture: g });
}
