import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { FakeClient } from '../core/fakeClient';
import { CoreProvider } from '../core/react';
import type { DrapeState } from '../generated';
import { strings } from '../strings';
import { canRedrape, chooseFabric, isSwitchedOn, isWorn, pullHintText, readPulled, readStoredWorn, restoreWorn, showPullHint, storePulled, storeWorn, toggleWorn, wearOpenedExample, wornNote, wornStateText } from './wornLogic';
import { WornSwitch } from './WornSwitch';

const html = (client: FakeClient) => renderToStaticMarkup(createElement(CoreProvider, { client, children: createElement(WornSwitch) }));
const memory = (initial?: string) => {
  const data = new Map<string, string>(initial === undefined ? [] : [['moulage.worn', initial]]);
  return { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v) };
};

describe('Addosso logic', () => {
  it('says the state in words', () => {
    expect(wornStateText({ type: 'preparing' })).toBe('si prepara');
    expect(wornStateText({ type: 'falling' })).toBe('cade');
    expect(wornStateText({ type: 'still' })).toBe('fermo');
    expect(wornStateText({ type: 'off' })).toBeNull();
    expect(wornStateText({ type: 'unavailable', reason: 'notSewn' })).toBeNull();
  });
  it('hints that the cloth can be pulled in Corpo, with the garment on screen, until it was once (D160)', () => {
    expect(showPullHint('body', { type: 'falling' }, false)).toBe(true);
    expect(showPullHint('body', { type: 'still' }, false)).toBe(true);
    expect(showPullHint('body', { type: 'still' }, true)).toBe(false);
    expect(showPullHint('body', { type: 'preparing' }, false)).toBe(false);
    expect(showPullHint('body', { type: 'unavailable', reason: 'unstable' }, false)).toBe(false);
    expect(showPullHint('pieces', { type: 'still' }, false)).toBe(false);
    expect(pullHintText(false)).toBe('Trascina il tessuto per tirarlo.');
    expect(pullHintText(true)).toBe('Tieni premuto sul tessuto, poi trascina per tirarlo.');
    const m = memory();
    expect(readPulled(m)).toBe(false);
    storePulled(m);
    expect(readPulled(m)).toBe(true);
    expect(readPulled(null)).toBe(false);
  });
  it('has a different sentence for each reason', () => {
    const notes = (['noPieces', 'notSewn', 'notMeshed', 'notBuilt', 'notPlaced', 'deviceLimits', 'tooBig', 'deviceLost', 'unstable', 'fellOff'] as const).map((reason) => wornNote({ type: 'unavailable', reason }));
    expect(notes[0]).toBe('Non c’è ancora un capo da mettere addosso: traccia le linee in Linee, poi tocca una zona in Pezzi, o apri un esempio.');
    expect(new Set(notes).size).toBe(10);
    expect(notes.every((n) => typeof n === 'string' && n.length > 0)).toBe(true);
    expect(wornNote({ type: 'still' })).toBeNull();
  });
  it('says a garment too big for this device as the garment to change, not the device (M4-T28)', () => {
    const big: DrapeState = { type: 'unavailable', reason: 'tooBig' };
    expect(wornNote(big)).toBe('Questo capo è troppo grande per vederlo addosso: accorcialo o stringilo.');
    expect(wornNote(big)).not.toBe(wornNote({ type: 'unavailable', reason: 'deviceLimits' }));
    expect(canRedrape(big)).toBe(false);
  });
  it('says a border the cloth cannot follow, not a seam left open (M4-b m1)', () => {
    expect(wornNote({ type: 'unavailable', reason: 'notMeshed' })).toBe('Un pezzo ha un bordo troppo corto o che si tocca: sposta la linea lì vicino.');
    expect(wornNote({ type: 'unavailable', reason: 'notMeshed' })).not.toContain('cucitura');
  });
  it('says a garment that slid off, and to turn the mirror on only when it is off (M4-b M3)', () => {
    const fell: DrapeState = { type: 'unavailable', reason: 'fellOff' };
    expect(wornNote(fell, true)).toBe('Il capo non sta su: scivola via dal corpo.');
    expect(wornNote(fell, false)).toBe('Il capo non sta su: scivola via dal corpo. Accendi Specchio per provarlo addosso.');
    expect(wornNote({ type: 'unavailable', reason: 'unstable' }, false)).not.toContain('Specchio');
    expect(canRedrape(fell)).toBe(true);
  });
  it('is on from preparing to still, redrape only when falling or still', () => {
    const kinds: DrapeState[] = [
      { type: 'off' },
      { type: 'preparing' },
      { type: 'falling' },
      { type: 'still' },
      { type: 'unavailable', reason: 'deviceLost' },
      { type: 'unavailable', reason: 'unstable' },
    ];
    expect(kinds.map(isWorn)).toEqual([false, true, true, true, false, false]);
    expect(kinds.map(canRedrape)).toEqual([false, false, true, true, false, true]);
  });
  it('remembers the switch and survives a broken storage', () => {
    const s = memory();
    expect(readStoredWorn(s)).toBe(false);
    storeWorn(true, s);
    expect(readStoredWorn(s)).toBe(true);
    storeWorn(false, s);
    expect(readStoredWorn(s)).toBe(false);
    const broken = {
      getItem: () => {
        throw new Error('denied');
      },
      setItem: () => {
        throw new Error('denied');
      },
    };
    expect(readStoredWorn(broken)).toBe(false);
    expect(() => storeWorn(true, broken)).not.toThrow();
    expect(readStoredWorn(null)).toBe(false);
  });
  it('sends the remembered switch at start, only when it was on', () => {
    const a = new FakeClient();
    restoreWorn(a, memory('1'));
    expect(a.dispatched).toContainEqual({ type: 'setWorn', on: true });
    const b = new FakeClient();
    restoreWorn(b, memory());
    expect(b.dispatched.some((c) => c.type === 'setWorn')).toBe(false);
  });
  it('the switch is on whatever the garment does, off only when it is off', () => {
    const states: DrapeState[] = [
      { type: 'off' },
      { type: 'preparing' },
      { type: 'falling' },
      { type: 'still' },
      { type: 'unavailable', reason: 'notSewn' },
      { type: 'unavailable', reason: 'unstable' },
    ];
    expect(states.map(isSwitchedOn)).toEqual([false, true, true, true, true, true]);
  });
  it('a tap on a switch that shows on because the garment is unavailable turns it off', () => {
    for (const reason of ['noPieces', 'notSewn', 'notMeshed', 'notBuilt', 'notPlaced', 'deviceLimits', 'tooBig', 'deviceLost'] as const) {
      const client = new FakeClient();
      const s = memory();
      client.wornUnavailable = reason;
      toggleWorn(client, s);
      expect(client.getState()?.drape.state).toEqual({ type: 'unavailable', reason });
      toggleWorn(client, s);
      expect(client.dispatched.at(-1)).toEqual({ type: 'setWorn', on: false });
      expect(client.getState()?.drape.state).toEqual({ type: 'off' });
      expect(readStoredWorn(s)).toBe(false);
      expect(html(client)).toContain('aria-checked="false"');
    }
  });
  it('a tap asks for the opposite and remembers it', () => {
    const client = new FakeClient();
    const s = memory();
    toggleWorn(client, s);
    expect(client.getState()?.drape.state).toEqual({ type: 'preparing' });
    expect(readStoredWorn(s)).toBe(true);
    toggleWorn(client, s);
    expect(client.getState()?.drape.state).toEqual({ type: 'off' });
    expect(readStoredWorn(s)).toBe(false);
  });
});

describe('"Addosso" turns on with an example', () => {
  const session = () => {
    const data = new Map<string, string>();
    return { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v) };
  };
  const wear = (client: FakeClient, s = session(), search = '', storage = memory()) => wearOpenedExample(client, { search, storage, session: s });
  const sent = (client: FakeClient) => client.dispatched.filter((c) => c.type === 'setWorn');

  it('turns the switch on, without remembering it', () => {
    const client = new FakeClient();
    const storage = memory();
    wear(client, session(), '?esempio=abito', storage);
    expect(sent(client)).toEqual([{ type: 'setWorn', on: true }]);
    expect(client.getState()?.drape.state).toEqual({ type: 'preparing' });
    expect(readStoredWorn(storage)).toBe(false);
  });
  it('respects a switch turned off in this session, until it is turned on again', () => {
    const client = new FakeClient();
    const s = session();
    wear(client, s);
    toggleWorn(client, memory(), s);
    wear(client, s);
    expect(client.getState()?.drape.state).toEqual({ type: 'off' });
    expect(sent(client)).toHaveLength(2);
    toggleWorn(client, memory(), s);
    toggleWorn(client, memory(), s);
    client.dispatch({ type: 'setWorn', on: false });
    wear(client, s);
    expect(client.getState()?.drape.state).toEqual({ type: 'off' });
  });
  it('sends nothing with ?addosso=no, with the switch remembered on, or already on', () => {
    const client = new FakeClient();
    wear(client, session(), '?esempio=abito&addosso=no');
    wear(client, session(), '', memory('1'));
    expect(sent(client)).toHaveLength(0);
    client.dispatch({ type: 'setWorn', on: true });
    wear(client);
    expect(sent(client)).toHaveLength(1);
  });
  it('goes off again, with nothing said, when the garment cannot go on', () => {
    for (const reason of ['deviceLimits', 'notSewn', 'notBuilt'] as const) {
      const client = new FakeClient();
      client.wornUnavailable = reason;
      wear(client);
      expect(client.getState()?.drape.state).toEqual({ type: 'off' });
      expect(html(client)).not.toContain('worn-note');
      // Asked for by hand, the reason is said as before.
      toggleWorn(client, memory(), session());
      expect(client.getState()?.drape.state).toEqual({ type: 'unavailable', reason });
    }
  });
});

describe('Addosso switch', () => {
  it('is off at first, with no state and no button', () => {
    const out = html(new FakeClient());
    expect(out).toContain('aria-checked="false"');
    expect(out).toContain(strings.worn.title);
    expect(out).not.toContain('worn-state');
    expect(out).not.toContain('worn-redrape');
  });
  it('shows the state and "Rimetti addosso" when worn', () => {
    const client = new FakeClient();
    client.dispatch({ type: 'setWorn', on: true });
    let out = html(client);
    expect(out).toContain('aria-checked="true"');
    expect(out).toContain('si prepara');
    expect(out).not.toContain('worn-redrape');
    client.advanceDrape();
    out = html(client);
    expect(out).toContain('cade');
    expect(out).toContain(strings.worn.redrape);
    client.advanceDrape();
    expect(html(client)).toContain('fermo');
  });
  it('"Rimetti addosso" sends redrape and starts again', () => {
    const client = new FakeClient();
    client.dispatch({ type: 'setWorn', on: true });
    client.advanceDrape();
    client.dispatch({ type: 'redrape' });
    expect(client.dispatched.at(-1)).toEqual({ type: 'redrape' });
    expect(html(client)).toContain('si prepara');
  });
  it('shows on, with a sentence by reason, when it is not available', () => {
    for (const reason of ['noPieces', 'notSewn', 'notMeshed', 'notBuilt', 'notPlaced', 'deviceLimits', 'tooBig', 'deviceLost'] as const) {
      const client = new FakeClient();
      client.wornUnavailable = reason;
      client.dispatch({ type: 'setWorn', on: true });
      const out = html(client);
      expect(out).toContain('aria-checked="true"');
      expect(out).toContain(strings.worn.unavailable[reason]);
      expect(out).not.toContain('worn-redrape');
    }
  });
  it('says a garment that blew up cannot fall, and offers "Rimetti addosso"', () => {
    const client = new FakeClient();
    client.dispatch({ type: 'setWorn', on: true });
    client.advanceDrape();
    client.loseDrape('unstable');
    const out = html(client);
    expect(out).toContain(strings.worn.unavailable.unstable);
    expect(out).toContain('Questo capo non riesce a cadere addosso');
    expect(out).toContain('worn-redrape');
    expect(out).toContain(strings.worn.redrape);
    client.dispatch({ type: 'redrape' });
    expect(client.getState()?.drape.state).toEqual({ type: 'preparing' });
    expect(html(client)).toContain('si prepara');
  });
  it('says a garment that slid off with the mirror off, and offers "Rimetti addosso"', () => {
    const client = new FakeClient();
    expect(client.getState()?.lines.symmetry).toBe(false);
    client.dispatch({ type: 'setWorn', on: true });
    client.advanceDrape();
    client.loseDrape('fellOff');
    const out = html(client);
    expect(out).toContain('Il capo non sta su: scivola via dal corpo.');
    expect(out).toContain(strings.worn.fellOffMirror);
    expect(out).toContain('worn-redrape');
    client.dispatch({ type: 'redrape' });
    expect(client.getState()?.drape.state).toEqual({ type: 'preparing' });
  });
  it('stays on with the sentence when the device is lost while worn', () => {
    const client = new FakeClient();
    client.dispatch({ type: 'setWorn', on: true });
    client.loseDrape('deviceLost');
    const out = html(client);
    expect(out).toContain('aria-checked="true"');
    expect(out).toContain('La scheda grafica si è interrotta');
  });
  it('is not there in Linee, and is in Corpo, Pezzi and Cartamodello', () => {
    const client = new FakeClient();
    for (const mode of ['body', 'pieces', 'pattern'] as const) {
      client.setInteraction({ mode });
      expect(html(client), mode).toContain('worn-switch');
    }
    client.setInteraction({ mode: 'lines' });
    expect(html(client)).toBe('');
  });
});

describe('the fabrics beside the switch (M4-T24)', () => {
  const on = () => {
    const c = new FakeClient();
    toggleWorn(c, memory());
    return c;
  };
  it('are hidden while the switch is off, five with Tela pressed once it is on', () => {
    expect(html(new FakeClient())).not.toContain('data-testid="fabrics"');
    const out = html(on());
    for (const n of ['Tela', 'Jeans', 'Seta', 'Jersey', 'Lana']) expect(out).toContain(`>${n}</button>`);
    expect(out).toMatch(/aria-pressed="true"[^>]*data-testid="fabric-tela"|data-testid="fabric-tela"[^>]*aria-pressed="true"/);
    expect(out.match(/aria-pressed="true"/g)).toHaveLength(1);
  });
  it('a tap sends setFabric as one gesture and shows it pressed; the active one sends nothing', () => {
    const c = on();
    const before = c.dispatched.length;
    chooseFabric(c, 'tela');
    expect(c.dispatched.length).toBe(before);
    chooseFabric(c, 'seta');
    expect(c.dispatched.slice(before).map((x) => x.type)).toEqual(['edit', 'endGesture']);
    expect(c.dispatched[before]).toMatchObject({ type: 'edit', edit: { type: 'setFabric', fabric: 'seta' } });
    expect(c.getState()?.avatar.fabric).toBe('seta');
    expect(html(c)).toMatch(/data-testid="fabric-seta"[^>]*aria-pressed="true"|aria-pressed="true"[^>]*data-testid="fabric-seta"/);
  });
  it('wait for the end of a gesture with the pointer: a tap sends nothing and the chips are disabled (M4-c m2)', () => {
    const c = on();
    c.setInteraction({ gestureActive: true });
    const before = c.dispatched.length;
    chooseFabric(c, 'seta');
    expect(c.dispatched.length).toBe(before);
    expect(html(c)).toContain('disabled');
    c.setInteraction({ gestureActive: false });
    chooseFabric(c, 'seta');
    expect(c.dispatched.length).toBeGreaterThan(before);
  });
});
