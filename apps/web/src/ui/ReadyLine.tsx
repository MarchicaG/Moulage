import { useRef, useState } from 'react';
import { useClient, useCoreSlice } from '../core/react';
import { buttonsLine, entryLine } from './entryLogic';
import { elasticRemedy, type ElasticRemedy } from './elasticLogic';
import { elasticRemedyLoss, offPattern, remedyLoss } from './lossLogic';
import { useGuideStep } from './Guide';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { selectEdge } from './printLogic';
import { SewCentre } from './SewCentre';
import { strings } from '../strings';
import { wearNow } from './wornLogic';
import { foldPlace, letterOf, sentence } from './patternLogic';
import { pieceLabel } from './piecesLogic';
import { fabricLine, readyState, backLapLabels, sewingList, type ReadyTarget } from './readyLogic';

/**
 * Over the table of the Cartamodello: "Pronto per la stampa", that nobody gets into it yet, or what is missing, how the garment is put
 * on with the zip it needs if it cannot be (`pattern.entry`, M8-T07: advice, never a block), the fabric to
 * buy, and the order of sewing that opens under it. It only reads what the core publishes
 * (`guide.printable`, `pattern.pages`, `pattern.fabric`, `pattern.sewing`); a tap on the first
 * thing that is missing selects its piece or edge. It sits above the table, never over it. `printSlot`
 * receives the place at its end where the print bar puts "Stampa".
 */
export function ReadyLine({ printSlot }: { printSlot?: (el: HTMLElement | null) => void } = {}) {
  const client = useClient();
  const pattern = useCoreSlice('pattern');
  const pieces = useCoreSlice('pieces')?.pieces ?? [];
  const guide = useCoreSlice('guide');
  const [open, setOpen] = useState(false);
  const state = readyState(pieces, guide);
  const why = guide?.missing?.why;
  const fold = why?.type === 'blocked' && why.why.type === 'notOnFold' ? why.why.piece : null;
  const place = foldPlace('pattern', pattern, guide);
  // The print bar says why: here only the short sign.
  const text = fold !== null && place === 'print' ? strings.ready.missing(`${pieceLabel(pieces, fold)} – ${strings.table.foldShort}`) : state.text;
  const fabric = fabricLine(pattern?.fabric ?? null, pieces);
  // While the guide is still on its way to the sewn centre, where the opening comes from, "it does not go on"
  // would contradict it: said again from the printing step on.
  const step = useGuideStep();
  const guided = step !== null && !step.finished && step.step?.done.kind !== 'downloaded';
  const said = entryLine(pattern, letterOf);
  const entry = guided && said?.tone === 'warn' ? null : said;
  // It prints, but nobody could wear it: that comes first, and "ready" is not said. The print stays where it was.
  const stuck = state.tone === 'ok' ? entry?.first : undefined;
  const tone = stuck === undefined ? state.tone : 'warn';
  const interaction = useCoreSlice('interaction');
  const beside = buttonsLine(pattern?.spareOpenings, interaction?.buttons);
  const loss = entry?.action == null ? null : remedyLoss(interaction?.losses?.remedy);
  // A waist too tight can stretch instead of opening.
  const elastic = entry === null ? null : elasticRemedy(pattern, interaction?.selection ?? null);
  const elasticLoss = elastic === null ? null : elasticRemedyLoss(interaction?.losses?.elastic);
  const off = offPattern(pattern);
  const locked = useGestureLocked();
  const row = useRef<HTMLDivElement>(null);
  const steps = sewingList(pattern?.sewing ?? [], pattern?.closures, pattern?.slits, pattern?.slitEdges, backLapLabels(pattern), pattern?.closureEdges, pattern?.flounces?.[0], pattern?.elastics);

  const go = (target: ReadyTarget | null) => {
    if (target === null || clientGestureLocked(client)) return;
    if (target.curve === undefined) client.dispatch({ type: 'selectPiece', id: target.piece });
    else selectEdge(client, target.piece, target.curve);
  };

  const putZip = (curve: number) => {
    if (clientGestureLocked(client)) return;
    // The button goes away with the zip: the focus passes to what is beside it.
    row.current?.querySelector<HTMLElement>('[data-testid="ready-sewing-toggle"]')?.focus();
    client.dispatch({ type: 'setZip', curve, on: true, gesture: client.beginGesture() });
  };

  const putElastic = ({ piece, curve, mm, ask }: ElasticRemedy) => {
    if (clientGestureLocked(client)) return;
    row.current?.querySelector<HTMLElement>('[data-testid="ready-sewing-toggle"]')?.focus();
    // Its border is selected with it: there is its width, and what it takes away.
    selectEdge(client, piece, curve);
    if (ask) return;
    const gesture = client.beginGesture();
    client.dispatch({ type: 'setElastic', curve, mm, gesture });
    client.dispatch({ type: 'endGesture', gesture });
    wearNow(client);
  };

  return (
    <div className="ready" data-testid="ready" data-tone={tone}>
      <div ref={row} className="ready-row">
        <div className="ready-text">
        {state.target === null ? (
          <p className="ready-state" data-testid="ready-line" data-tone={tone} role="status">
            {stuck?.head ?? text}
          </p>
        ) : (
          <button className="ready-state" data-testid="ready-line" data-tone={state.tone} onClick={() => go(state.target)}>
            {text}
          </button>
        )}
        {fold !== null && place === 'ready' && <SewCentre piece={fold} where="ready" />}
        {(entry !== null || beside !== null || off !== null || fabric !== null) && (
        <div className="ready-more">
        {entry !== null && (
          <div className="ready-entry" data-testid="ready-entry" data-tone={entry.tone}>
            <p data-testid="ready-entry-text">
              {stuck?.rest ?? entry.text}
              {loss !== null && ` ${loss}`}
              {elasticLoss !== null && ` ${elasticLoss}`}
            </p>
            {entry.action !== null && (
              <button data-testid="ready-zip" title={entry.action.title} disabled={locked} onClick={() => putZip(entry.action!.curve)}>
                {entry.action.text}
              </button>
            )}
            {elastic !== null && (
              <button data-testid="ready-elastic" disabled={locked} onClick={() => putElastic(elastic)}>
                {entry.action === null ? strings.elastic.remedy : strings.elastic.remedyOr}
              </button>
            )}
          </div>
        )}
        {beside !== null && (
          <div className="ready-entry" data-testid="ready-buttons" data-tone={beside.tone}>
            <p>{beside.text}</p>
          </div>
        )}
        {off !== null && (
          <div className="ready-entry" data-testid="ready-off" data-tone="warn">
            <p>{off}</p>
          </div>
        )}
        {fabric !== null &&
          (fabric.piece === null ? (
            <p className="ready-fabric" data-testid="ready-fabric">
              {fabric.text}
            </p>
          ) : (
            <button className="ready-fabric" data-testid="ready-fabric" data-tone="warn" onClick={() => go({ piece: fabric.piece! })}>
              {fabric.text}
            </button>
          ))}
        </div>
        )}
        </div>
        {steps.length > 0 && (
          <button className="ready-toggle" data-testid="ready-sewing-toggle" aria-expanded={open} onClick={() => setOpen(!open)}>
            {strings.ready.howTo}
          </button>
        )}
        {printSlot !== undefined && <div ref={printSlot} className="ready-print" />}
      </div>
      {open && steps.length > 0 && (
        <ol className="ready-steps" data-testid="ready-sewing" aria-label={strings.ready.howToTitle}>
          {steps.map((s, i) => (
            <li key={i}>{sentence(s)}</li>
          ))}
        </ol>
      )}
    </div>
  );
}
