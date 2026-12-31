import { useMemo, useState, type ReactNode } from 'react';
import { useClient, useCoreSlice } from '../core/react';
import type { SelectionView } from '../generated';
import { strings } from '../strings';
import { BandRow } from './BandRow';
import { CollarRow } from './CollarRow';
import { CuffRow } from './CuffRow';
import { CentreRow } from './EdgeReadout';
import { asksMirror } from './elasticLogic';
import { ElasticRow } from './ElasticRow';
import { FacingRow } from './FacingRow';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { FlounceRow } from './FlounceRow';
import { PocketRow } from './PocketRow';
import { ToolContext, type ToolPlace } from './toolContext';
import { firstTools, planTools, toolsOf, type ToolKind } from './toolPlan';
import { ZipRow } from './ZipRow';

const keyOf = (s: SelectionView | null): string => (s === null ? '' : s.type === 'edge' ? `${s.piece} ${s.curve}` : s.type === 'centre' ? `c${s.curve}` : `${s.type}${s.id}`);

/**
 * The tools of the edge or of the line selected, on the table and in Linee: what makes sense there first, the
 * rest behind "More", and one place for one sentence, that of the tool pointed at or tapped. `centre`: with the
 * choice of the centre. `before` and `after` stand in the row, round the tools.
 */
export function EdgeTools({ place, centre = false, before, after, className = '' }: { place: 'table' | 'lines'; centre?: boolean; before?: ReactNode; after?: ReactNode; className?: string }) {
  const pattern = useCoreSlice('pattern');
  const interaction = useCoreSlice('interaction');
  const lines = useCoreSlice('lines');
  const half = place === 'table' && asksMirror(pattern, lines?.symmetry ?? true, interaction?.selection ?? null);
  const [slot, setSlot] = useState<HTMLElement | null>(null);
  // Of half a garment no border is known to be the waist: the waistband waits for Mirror as the elastic does.
  const tools = useMemo(() => toolsOf(pattern, interaction, place, centre).filter((t) => !half || t.kind !== 'band' || t.on), [pattern, interaction, place, centre, half]);
  const edge = keyOf(interaction?.selection ?? null);
  const offered = `${edge} ${tools.map((t) => t.kind).join(' ')}`;
  const [seen, setSeen] = useState<{ edge: string; offered: string; kept: ToolKind[]; open: boolean; asked: ToolKind | null }>({ edge: '', offered: '', kept: [], open: false, asked: null });
  const [over, setOver] = useState<ToolKind | null>(null);
  let now = seen;
  if (seen.offered !== offered) {
    const same = seen.edge === edge;
    now = { edge, offered, kept: firstTools(tools), open: same && seen.open, asked: same ? seen.asked : null };
    setSeen(now);
    if (!same) setOver(null);
  }
  const asked = over ?? now.asked;
  const plan = planTools(tools, now.kept, now.open, asked);
  // The way to the rest is said first; a tool pointed at says its own.
  const says = half && asked === null ? plan.says.filter((k) => tools.some((t) => t.kind === k && t.warn)) : plan.says;
  const context = useMemo<ToolPlace>(() => ({ shown: plan.shown, says, asked, slot }), [plan.shown.join(), says.join(), asked, slot]); // eslint-disable-line react-hooks/exhaustive-deps
  if (tools.length === 0 && !half && !before && after == null) return null;
  const kindAt = (target: EventTarget): ToolKind | null => ((target as Element).closest<HTMLElement>('[data-tool]')?.dataset.tool as ToolKind | undefined) ?? null;
  const ask = (kind: ToolKind | null) => {
    if (kind !== null && kind !== seen.asked) setSeen((s) => ({ ...s, asked: kind }));
  };
  return (
    <ToolContext.Provider value={context}>
      <div className={`edge-tools ${className}`.trim()} data-testid="edge-tools">
        <div
          className="edge-row"
          onClickCapture={(e) => ask(kindAt(e.target))}
          onFocusCapture={(e) => ask(kindAt(e.target))}
          onPointerOver={(e) => {
            if (e.pointerType === 'mouse') setOver(kindAt(e.target));
          }}
          onPointerLeave={() => setOver(null)}
        >
          {before}
          {centre && <CentreRow />}
          <ZipRow />
          <PocketRow />
          <BandRow />
          <CuffRow />
          <ElasticRow />
          <FacingRow />
          <CollarRow />
          <FlounceRow place={place} />
          {half && lines?.rightHalf !== true && <MirrorButton />}
          {after}
          {(plan.folded > 0 || now.open) && (
            <button type="button" className="edge-more" data-testid="edge-more" aria-expanded={now.open} aria-label={now.open ? strings.tools.less : strings.tools.moreLabel(plan.folded)} onClick={() => setSeen({ ...now, open: !now.open })}>
              {now.open ? strings.tools.less : strings.tools.more(plan.folded)}
            </button>
          )}
        </div>
        <div ref={setSlot} className="edge-say">
          {half && asked === null && (
            <p className="zip-help" data-tone="info" data-testid="half-help">
              {lines?.rightHalf === true ? strings.elastic.across : strings.elastic.half}
            </p>
          )}
        </div>
      </div>
    </ToolContext.Provider>
  );
}

/** The mirror from where it is missed: one tap, one step of Annulla; not there where the core would refuse it (`LinesView.rightHalf`). */
function MirrorButton() {
  const client = useClient();
  const locked = useGestureLocked();
  return (
    <button
      type="button"
      className="edge-more"
      data-testid="half-mirror"
      disabled={locked}
      onClick={() => {
        if (!clientGestureLocked(client)) client.dispatch({ type: 'edit', edit: { type: 'setSymmetry', on: true }, gesture: client.beginGesture() });
      }}
    >
      {strings.elastic.mirror}
    </button>
  );
}
