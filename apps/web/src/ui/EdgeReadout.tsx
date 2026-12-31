import { useClient, useCoreSlice } from '../core/react';
import { clientGestureLocked, useGestureLocked } from './gestureLock';
import { BUTTON_SIZES, FIRST_BUTTON_MM, buttonsShut, type ButtonSize } from './lapLogic';
import { centreLoss } from './lossLogic';
import { elasticOn } from './elasticLogic';
import { strings } from '../strings';
import { ToolHelp } from './toolContext';
import { centreChoice, gatherChoice, type CentreChoice, type CentreName } from './patternLogic';

const CENTRE_KINDS: readonly CentreName[] = ['fold', 'seam', 'open'];

/**
 * The chips Piega / Cucitura / Aperto / Bottoni of a selected centre edge, and under them one line
 * about the one that is on; with the buttons, their three sizes too. The chip on is lit; a tap on
 * another is one step of Annulla (`setEdgeCentre`, or `setButtons` for the whole centre), a tap on
 * the one that is on does nothing.
 */
export function CentreChips({
  choice,
  locked,
  onKind,
  onButtons,
  loss = null,
  shut = null,
  className = '',
}: {
  choice: CentreChoice;
  locked: boolean;
  onKind: (kind: CentreName) => void;
  onButtons: (mm: ButtonSize) => void;
  /** What the other chips would take off the pattern. */
  loss?: string | null;
  /** Why the buttons cannot go here, and what to do first: their chip is greyed and does nothing. */
  shut?: string | null;
  className?: string;
}) {
  const told = [shut, loss].filter((s) => s !== null).join(' ');
  return (
    <div className={`pt-centre ${className}`.trim()} data-testid="centre-chips" data-tool="centre">
      <div className="group joined" role="group" aria-label={strings.table.centreGroup}>
        {CENTRE_KINDS.map((k) => (
          <button
            key={k}
            type="button"
            className="seg"
            data-testid={`centre-${k}`}
            aria-pressed={choice.current === k}
            disabled={locked}
            onClick={() => {
              if (choice.current !== k) onKind(k);
            }}
          >
            {strings.table.centreKind[k]}
          </button>
        ))}
        <button
          type="button"
          className="seg"
          data-testid="centre-buttons"
          aria-pressed={choice.current === 'buttons'}
          aria-disabled={shut !== null || undefined}
          disabled={locked}
          onClick={() => {
            if (choice.current !== 'buttons' && shut === null) onButtons(FIRST_BUTTON_MM);
          }}
        >
          {strings.table.buttons}
        </button>
      </div>
      {choice.current === 'buttons' && (
        <div className="group joined" role="group" aria-label={strings.table.buttonSizeGroup}>
          {BUTTON_SIZES.map((mm) => (
            <button
              key={mm}
              type="button"
              className="seg"
              data-testid={`button-size-${mm}`}
              aria-pressed={choice.buttonMm === mm}
              disabled={locked}
              onClick={() => {
                if (choice.buttonMm !== mm) onButtons(mm);
              }}
            >
              {strings.table.buttonSize[mm]}
            </button>
          ))}
        </div>
      )}
      <ToolHelp kinds={['centre']} className="pt-centre-help" testid="centre-help" tone={choice.problem == null && told === '' ? 'info' : 'warn'}>
        {choice.problem != null && strings.table.buttonsProblem[choice.problem]}
        {/* What the other choices take away is read before what this one is. */}
        {choice.problem == null && told === '' && (choice.current === 'buttons' ? strings.table.buttonsHelp(choice.buttonMm ?? FIRST_BUTTON_MM) : strings.table.centreHelp[choice.current])}
        {told !== '' && `${choice.problem != null ? ' ' : ''}${told}`}
      </ToolHelp>
    </div>
  );
}

/**
 * The chips of the selected edge, if it is a centre: with the core, they send `setEdgeCentre` for the centre of the edge.
 * `unsewnOnly`: not on a sewn centre, whose slider of the zip would be under them on the table of a phone.
 */
export function CentreRow({ className = '', unsewnOnly = false }: { className?: string; unsewnOnly?: boolean }) {
  const client = useClient();
  const pattern = useCoreSlice('pattern');
  const interaction = useCoreSlice('interaction');
  const selection = interaction?.selection ?? null;
  const locked = useGestureLocked();
  const choice = centreChoice(pattern, selection);
  if (choice === null || (unsewnOnly && choice.current === 'seam')) return null;
  return (
    <CentreChips
      choice={choice}
      loss={centreLoss(interaction?.losses)}
      shut={buttonsShut(interaction?.buttonsShut)}
      locked={locked}
      className={className}
      onButtons={(mm) => {
        if (!clientGestureLocked(client)) client.dispatch({ type: 'setButtons', curve: choice.centre, mm, gesture: client.beginGesture() });
      }}
      onKind={(kind) => {
        if (clientGestureLocked(client)) return;
        client.dispatch({
          type: 'edit',
          edit: { type: 'setEdgeCentre', edge: { piece: choice.piece, curve: choice.centre }, kind },
          gesture: client.beginGesture(),
        });
      }}
    />
  );
}

/**
 * The discreet row about the selected edge ("Cucitura A · 220 mm · margine 10 mm"), and the number
 * beside the finger while a margin or the hem is dragged ("12 mm", "orlo +40 mm"). Both are text
 * from the state the core sends: nothing is computed here.
 */
export function EdgeReadout({ text }: { text: string }) {
  return (
    <p className="pt-readout" data-testid="edge-readout" role="status">
      {text}
    </p>
  );
}

/** The number beside the finger; `x` and `y` are px in the panel, and it keeps inside it. */
export function DragChip({ text, x, y, width }: { text: string; x: number; y: number; width: number }) {
  const right = x + 20 + 110 > width;
  return (
    <span
      className="pt-drag"
      data-testid="drag-readout"
      style={{ left: right ? Math.min(x - 20, width - 8) : x + 20, top: Math.max(8, y - 44), transform: right ? 'translateX(-100%)' : undefined }}
      aria-live="off"
    >
      {text}
    </span>
  );
}

/**
 * "Arriccia" for the selected free edge that is opened (`setEdgeGathered`, one tap, one step of
 * Annulla): on, the edge is wavy and goes back under the needle to its length before the opening
 * (an elastic, a bias binding); off, it stays flared. Nothing for an edge that is closed.
 */
export function GatherRow({ className = '' }: { className?: string }) {
  const client = useClient();
  const pattern = useCoreSlice('pattern');
  const selection = useCoreSlice('interaction')?.selection ?? null;
  const locked = useGestureLocked();
  const choice = gatherChoice(pattern, selection);
  // An elastic gathers its border by itself: its own row says it.
  if (choice === null || elasticOn(pattern, choice.curve) !== null) return null;
  return (
    <button
      type="button"
      role="switch"
      className={`switch pt-gather-switch ${className}`.trim()}
      data-testid="gather-switch"
      aria-checked={choice.on}
      title={strings.table.gatherHelp}
      disabled={locked}
      onClick={() => {
        if (clientGestureLocked(client)) return;
        const gesture = client.beginGesture();
        client.dispatch({ type: 'edit', edit: { type: 'setEdgeGathered', edge: { piece: choice.piece, curve: choice.curve }, on: !choice.on }, gesture });
        client.dispatch({ type: 'endGesture', gesture });
      }}
    >
      <span className="switch-track" aria-hidden="true">
        <span className="switch-thumb" />
      </span>
      <span>{strings.table.gatherSwitch}</span>
    </button>
  );
}
