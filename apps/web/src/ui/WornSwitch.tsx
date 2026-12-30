import { useEffect, useState } from 'react';
import { createPortal } from 'react-dom';
import { useClient, useCoreSlice } from '../core/react';
import { Icon } from './Icon';
import { useCompact } from './layoutLogic';
import { useGestureLocked } from './gestureLock';
import { strings } from '../strings';
import { leftOutText } from './flounceLogic';
import { SewCentre } from './SewCentre';
import { offTheFold, foldPlace } from './patternLogic';
import { pieceLabel } from './piecesLogic';
import { canRedrape, chooseFabric, isSwitchedOn, pullHintText, readPulled, restoreWorn, showFabrics, showPullHint, storePulled, storeWorn, toggleWorn, wornNote, wornStateText } from './wornLogic';

/**
 * "Addosso": the garment as real cloth on the body. A switch with its state in words, "Rimetti
 * addosso" while it is on, and a short sentence when it cannot go on (the switch stays on, as the core holds it, and a tap turns it off).
 * View state: remembered in `localStorage` and sent to the core at start, never in the document.
 * Hidden in Linee, where the body is needed; the state is kept.
 */
export function WornSwitch({ sheetSlot = null }: { sheetSlot?: HTMLElement | null } = {}) {
  const compact = useCompact();
  const client = useClient();
  const interaction = useCoreSlice('interaction');
  const mode = interaction?.mode ?? 'body';
  const pulling = interaction?.pullingCloth ?? false;
  const [pulled, setPulled] = useState(() => readPulled());
  const drape = useCoreSlice('drape');
  const mirror = useCoreSlice('lines')?.symmetry ?? true;
  const fabric = useCoreSlice('avatar')?.fabric;
  const kind = drape?.state.type;
  const locked = useGestureLocked();
  const pieces = useCoreSlice('pieces')?.pieces ?? [];
  const pattern = useCoreSlice('pattern');
  // A piece refused on the fold is why the garment cannot be worn: said here, with its button, where no other place shows it.
  const unfolded = pattern?.pieces.find(offTheFold);

  useEffect(() => restoreWorn(client), [client]);
  // What the core could not do is not remembered: next start it is off.
  useEffect(() => {
    if (kind === 'unavailable') storeWorn(false);
  }, [kind]);

  useEffect(() => {
    if (!pulling) return;
    storePulled();
    setPulled(true);
  }, [pulling]);

  if (drape === null || mode === 'lines') return null;
  const on = isSwitchedOn(drape.state);
  const text = wornStateText(drape.state);
  const fold = drape.state.type === 'unavailable' && foldPlace(mode, pattern, null) === 'worn' && unfolded?.refused?.type === 'notOnFold' ? unfolded : null;
  const note = fold?.refused?.type === 'notOnFold' ? `${pieceLabel(pieces, fold.id)}: ${strings.table.foldRefusal[fold.refused.why]}` : wornNote(drape.state, mirror);
  const leftOut = leftOutText(drape);
  const controls = (
    <>
      {showFabrics(drape.state) ? (
        <div className="fabric-chips" role="group" aria-label={strings.worn.fabricsLabel} data-testid="fabrics">
          {strings.worn.fabrics.map((f) => (
            <button key={f.key} type="button" className="chip" data-testid={`fabric-${f.key}`} aria-pressed={fabric === f.key} disabled={locked} onClick={() => chooseFabric(client, f.key)}>
              {f.name}
            </button>
          ))}
        </div>
      ) : null}
      {canRedrape(drape.state) ? (
        <button type="button" className="worn-redrape quiet with-icon" data-testid="worn-redrape" title={strings.worn.redrape} onClick={() => client.dispatch({ type: 'redrape' })}>
          <Icon name="again" />
          <span>{strings.worn.redrape}</span>
        </button>
      ) : null}
    </>
  );
  const notes = (
    <>
      {leftOut !== null ? (
        <p className="worn-note worn-left-out" data-testid="flounce-left-out" role="status">
          {leftOut}
        </p>
      ) : null}
      {note !== null ? (
        <p className="worn-note" data-testid="worn-note" role="status">
          {note}
        </p>
      ) : null}
      {fold !== null ? <SewCentre piece={fold.id} where="worn" /> : null}
    </>
  );
  const hint = showPullHint(mode, drape.state, pulled) ? (
    <p className="worn-hint" data-testid="worn-hint">
      {pullHintText()}
    </p>
  ) : null;
  const inSheet = compact && sheetSlot !== null;
  return (
    <div className="worn-card" data-testid="worn-card" data-state={drape.state.type}>
      <div className="worn-row">
        <button type="button" role="switch" className="switch" data-testid="worn-switch" aria-checked={on} onClick={() => toggleWorn(client)}>
          <span className="switch-track" aria-hidden="true">
            <span className="switch-thumb" />
          </span>
          <span>{strings.worn.title}</span>
        </button>
        {text !== null ? (
          <span className="worn-state" data-testid="worn-state" role="status">
            {text}
          </span>
        ) : null}
        {inSheet ? null : controls}
      </div>
      {inSheet && on ? null : hint}
      {inSheet ? null : notes}
      {/* On a phone the sentence is in the sheet too: over the body it covered head and neckline. */}
      {inSheet && on ? createPortal(<div className="worn-sheet-body" data-testid="worn-sheet">{controls}{notes}{hint}</div>, sheetSlot) : null}
    </div>
  );
}
