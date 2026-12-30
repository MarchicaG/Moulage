import { useEffect, useRef, useState, type ReactNode } from 'react';
import { useClient, useCoreSlice } from '../core/react';
import { attachKeyboard } from '../input/keyboard';
import { InputHub } from '../input/pointer';
import { Guide } from './Guide';
import { DevOverlay } from './DevOverlay';
import { BodyPanel } from './BodyPanel';
import { CanvasCursor } from './CanvasCursor';
import { useCompact } from './layoutLogic';
import { ResumeBar } from './FileMenu';
import { LinesBar, MirrorSwitch, TraceChip } from './LinesBar';
import { LinesProblems } from './LinesProblems';
import { LineList } from './KeyPath';
import { LinesHint } from './LinesHint';
import { PatternTable } from './PatternTable';
import { ReadyLine } from './ReadyLine';
import { PrintBar } from './PrintBar';
import { PiecesBar } from './PiecesBar';
import { SplitView } from './SplitView';
import { SnapChip } from './SnapChip';
import { Toasts } from './Toasts';
import { TopBar } from './TopBar';
import { Viewport } from './Viewport';
import { ViewDock } from './ViewDock';
import { WornSwitch } from './WornSwitch';
import { strings } from '../strings';

/**
 * The frame of the interface: top bar, viewport and, depending on the mode, a side panel (above
 * 900 px) or a sheet at the bottom (below). The viewport takes the rest of the screen.
 *
 * Modes: Corpo shows the body panel; Pezzi shows the list of pieces; Linee has no panel, its controls are over the viewport
 * (contextual bar, snap chip, notices: T19); on a phone they are in a tray under it, of one height with or without a
 * selection, so that the body does not move at a tap. `error` replaces the panel when the GPU is lost.
 */
export function Shell({ canvas, error }: { canvas: HTMLCanvasElement; error: ReactNode | null }) {
  const client = useClient();
  const mode = useCoreSlice('interaction')?.mode ?? 'body';
  const compact = useCompact();
  const inTray = compact && mode === 'lines';
  // On a phone the open print bar is a sheet under the table: it is drawn into this element.
  const [sheetSlot, setSheetSlot] = useState<HTMLElement | null>(null);
  // On a wider screen the closed bar is only its button, on the line over the table.
  const [printSlot, setPrintSlot] = useState<HTMLElement | null>(null);
  // On a phone the button of the print is on the table: from the body it is asked here, one more each time.
  const [printAsks, setPrintAsks] = useState(0);
  // On a phone "Addosso" keeps only its switch over the 3D view; fabrics, redrape and the sentence go in this sheet.
  const [wornSlot, setWornSlot] = useState<HTMLElement | null>(null);

  // One input hub for the life of the shell; effects attach and detach it (StrictMode safe).
  const hubRef = useRef<InputHub | null>(null);
  hubRef.current ??= new InputHub(client);
  const hub = hubRef.current;

  useEffect(() => attachKeyboard(client, hub), [client, hub]);

  return (
    <div className="app" data-mode={mode} data-compact={compact}>
      <TopBar />
      <Guide />
      <div className="stage">
        <SplitView
          bodyAction={(showTable) => (
            <button
              className="primary"
              data-testid="print-from-body"
              onClick={() => {
                showTable();
                setPrintAsks((n) => n + 1);
              }}
            >
              {strings.print.open}
            </button>
          )}
          second={
            mode === 'pattern' ? (
              <div className="pane-table">
                <ReadyLine printSlot={compact ? undefined : setPrintSlot} />
                <PatternTable compact={compact}>{compact ? <PrintBar compact sheetSlot={sheetSlot} asks={printAsks} /> : null}</PatternTable>
                {compact ? <div ref={setSheetSlot} className="pane-sheet" /> : <PrintBar buttonSlot={printSlot} />}
              </div>
            ) : null
          }
          first={
        <div className="body-pane">
          <div className="viewport-area">
            <Viewport canvas={canvas} hub={hub} />
            <CanvasCursor canvas={canvas} />
            <div className="overlays">
              <DevOverlay />
              <SnapChip />
              <Toasts />
              <ResumeBar />
              {inTray ? null : <LinesHint />}
              <LinesProblems />
              <WornSwitch sheetSlot={wornSlot} />
              {compact ? null : (
                <>
                  <LineList />
                  <TraceChip />
                  <MirrorSwitch />
                  <LinesBar />
                  <ViewDock hub={hub} />
                </>
              )}
            </div>
          </div>
          {/* On a phone nothing to touch lies over the garment: what turns the body and what a line asks for stand under it. */}
          {compact ? (
            <div className="body-foot" data-testid="body-foot">
              <MirrorSwitch />
              <ViewDock hub={hub} />
              {inTray ? (
                <div className="lines-tray" data-testid="lines-tray">
                  <LineList />
                  <LinesHint />
                  <TraceChip />
                  <LinesBar />
                </div>
              ) : null}
            </div>
          ) : null}
        </div>
          }
        />
        {compact && mode !== 'lines' ? <div ref={setWornSlot} className="worn-sheet" /> : null}
        {error ?? (mode === 'body' ? <BodyPanel /> : mode === 'pieces' ? <PiecesBar /> : null)}
      </div>
    </div>
  );
}
