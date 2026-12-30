import { useMemo, useRef, useState } from 'react';
import { useClient, useCoreSlice } from '../core/react';
import type { RefLineKey } from '../generated';
import { language } from '../i18n';
import { strings } from '../strings';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { edgeChoices, lineChoices, referenceChoices } from './keyPathLogic';
import { selectEdge } from './printLogic';

/**
 * The edges of the pieces as a list, for who uses the keyboard or a screen reader: what is picked here is
 * selected as with a tap on the table, and its rows (collar, cuff, flounce, zip) come next in the order of
 * Tab. Out of sight until it has the focus.
 */
export function EdgeList() {
  const client = useClient();
  const pattern = useCoreSlice('pattern');
  const pieces = useCoreSlice('pieces');
  const selection = useCoreSlice('interaction')?.selection ?? null;
  const groups = useMemo(() => edgeChoices(pattern, pieces?.pieces ?? []), [pattern, pieces, language]);
  if (groups.length === 0) return null;
  return (
    <div className="key-path">
      <select
        data-testid="edge-list"
        aria-label={strings.keys.edges}
        value={selection?.type === 'edge' ? `${selection.piece} ${selection.curve}` : ''}
        onChange={(e) => {
          const [piece, curve] = e.target.value.split(' ').map(Number);
          if (piece !== undefined && curve !== undefined && !clientGestureLocked(client)) selectEdge(client, piece, curve);
        }}
      >
        <option value="" disabled>
          {strings.keys.pickEdge}
        </option>
        {groups.map((g) => (
          <optgroup key={g.piece} label={g.name}>
            {g.edges.map((e) => (
              <option key={e.curve} value={`${g.piece} ${e.curve}`}>
                {e.text}
              </option>
            ))}
          </optgroup>
        ))}
      </select>
    </div>
  );
}

/**
 * The same in Linee: the lines drawn, and the references of the body with a button that traces the one
 * picked, which lights up on the body meanwhile.
 */
export function LineList() {
  const client = useClient();
  const lines = useCoreSlice('lines');
  const interaction = useCoreSlice('interaction');
  const locked = useGestureLocked();
  const [reference, setReference] = useState<RefLineKey | null>(null);
  const list = useRef<HTMLSelectElement>(null);
  const drawn = useMemo(() => lineChoices(lines), [lines, language]);
  if (interaction?.mode !== 'lines' || lines === null) return null;
  const pick = (line: RefLineKey | null) => {
    setReference(line);
    client.dispatch({ type: 'highlightReference', line });
  };
  const selection = interaction.selection;
  return (
    <div
      className="key-path"
      data-testid="line-list"
      onBlur={(e) => {
        if (reference !== null && !e.currentTarget.contains(e.relatedTarget)) pick(null);
      }}
    >
      <select ref={list} data-testid="reference-list" aria-label={strings.keys.references} value={reference ?? ''} onChange={(e) => pick(e.target.value as RefLineKey)}>
        <option value="" disabled>
          {strings.keys.pickReference}
        </option>
        {referenceChoices(lines.symmetry).map((key) => (
          <option key={key} value={key}>
            {strings.snap.refLine[key]}
          </option>
        ))}
      </select>
      {reference !== null && (
        <button
          type="button"
          data-testid="reference-trace"
          disabled={locked}
          onClick={() => {
            if (clientGestureLocked(client)) return;
            // The button goes away with what it traced: the focus stays here.
            list.current?.focus();
            client.dispatch({ type: 'traceReference', line: reference });
            pick(null);
          }}
        >
          {strings.trace[reference as keyof typeof strings.trace]}
        </button>
      )}
      {drawn.length > 0 && (
        <select
          data-testid="drawn-list"
          aria-label={strings.keys.lines}
          value={selection?.type === 'curve' ? selection.id : ''}
          onChange={(e) => {
            if (!clientGestureLocked(client)) client.dispatch({ type: 'selectCurve', id: Number(e.target.value) });
          }}
        >
          <option value="" disabled>
            {strings.keys.pickLine}
          </option>
          {drawn.map((l) => (
            <option key={l.id} value={l.id}>
              {l.text}
            </option>
          ))}
        </select>
      )}
    </div>
  );
}
